//! A map as the DXF the project holds: metres on the project's map system, a layer for each value asked for. A line and each
//! ring of a polygon is a polyline (its elevation when it has one, a 3D polyline when its points differ); a point is a POINT,
//! which keeps its height, and a circle round it, since a plan draws nothing for a POINT. `dxf::read` reads it as any drawing.

use std::fmt::Write;

use super::{Dataset, Geometry, Header, Layers, Point};
use crate::dxf::MAX_FILE_COORD;

/// The colours layers take in turn, standard indexes: dark enough on paper, and none of them meaning anything.
const COLORS: [u8; 12] = [154, 34, 94, 214, 54, 134, 14, 174, 74, 234, 114, 8];
/// The colour of a drawing of one layer: the drawing's ink.
const INK: u8 = 7;
/// The layers' line weight, hundredths of a millimetre: the finest pen, which a layer without one is drawn with, is faint on a
/// plan of a whole site.
const WEIGHT: i32 = 25;

/// The drawing of `data` on `layers`, headed by `header`, each point where `place` puts it on the map, metres; a point's mark
/// is `mark` metres across, or none at 0. `room` is asked now and then whether a drawing of so many bytes may go on.
pub fn dxf(
    data: &Dataset,
    layers: &Layers,
    header: &Header,
    place: impl Fn(&Point) -> Result<(f64, f64), String>,
    mark: f64,
    room: impl Fn(usize) -> Result<(), String>,
) -> Result<Vec<u8>, String> {
    let mut out = header.write();
    out.push_str("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1021\n9\n$INSUNITS\n70\n6\n0\nENDSEC\n");
    out.push_str("0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n");
    for (i, name) in layers.names.iter().enumerate() {
        let color = if let Some(own) = layers.colors.get(i) {
            *own
        } else if layers.names.len() == 1 {
            INK
        } else {
            COLORS.get(i % COLORS.len()).copied().unwrap_or(INK)
        };
        let _ = write!(out, "0\nLAYER\n2\n{name}\n70\n0\n62\n{color}\n6\nContinuous\n370\n{WEIGHT}\n");
    }
    out.push_str("0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
    let place = |p: &Point| {
        place(p).and_then(|(x, y)| match x.abs() <= MAX_FILE_COORD && y.abs() <= MAX_FILE_COORD {
            true => Ok((x, y)),
            false => Err(format!("{}, {} is past what a drawing holds", p.x, p.y)),
        })
    };
    let room: &Room = &room;
    let several = data.features.len() > 1;
    for (i, (f, layer)) in data.features.iter().zip(&layers.of).enumerate() {
        let layer = layers.names.get(*layer).map_or("0", String::as_str);
        if i % OFTEN == 0 {
            room(out.len())?;
        }
        for part in &f.parts {
            let drawn = match part {
                Geometry::Points(pts) => pts.iter().enumerate().try_for_each(|(i, p)| {
                    if i % OFTEN == 0 {
                        room(out.len())?;
                    }
                    point(&mut out, layer, p, &place, mark)
                }),
                Geometry::Lines(lines) => lines.iter().try_for_each(|l| polyline(&mut out, layer, l, false, &place, room)),
                Geometry::Polygons(polygons) => {
                    polygons.iter().flatten().try_for_each(|ring| polyline(&mut out, layer, ring, true, &place, room))
                }
            };
            drawn.map_err(|e| if several { format!("feature {}: {e}", i + 1) } else { e })?;
        }
    }
    room(out.len())?;
    out.push_str("0\nENDSEC\n0\nEOF\n");
    Ok(out.into_bytes())
}

/// How many features, or points of one, are written between two looks at how large the drawing has got.
const OFTEN: usize = 1024;

type Room<'a> = dyn Fn(usize) -> Result<(), String> + 'a;
type Place<'a> = dyn Fn(&Point) -> Result<(f64, f64), String> + 'a;

fn point(out: &mut String, layer: &str, p: &Point, place: &Place, mark: f64) -> Result<(), String> {
    let (x, y) = place(p)?;
    let _ = write!(out, "0\nPOINT\n8\n{layer}\n10\n{x}\n20\n{y}\n");
    if let Some(z) = p.z {
        let _ = write!(out, "30\n{z}\n");
    }
    if mark > 0.0 {
        let _ = write!(out, "0\nCIRCLE\n8\n{layer}\n10\n{x}\n20\n{y}\n40\n{}\n", mark / 2.0);
    }
    Ok(())
}

fn polyline(out: &mut String, layer: &str, pts: &[Point], closed: bool, place: &Place, room: &Room) -> Result<(), String> {
    let first = pts.first().and_then(|p| p.z);
    let closed = i32::from(closed);
    if pts.iter().all(|p| p.z == first) {
        let _ = write!(out, "0\nLWPOLYLINE\n8\n{layer}\n90\n{}\n70\n{closed}\n", pts.len());
        if let Some(z) = first {
            let _ = write!(out, "38\n{z}\n");
        }
        for (i, p) in pts.iter().enumerate() {
            if i % OFTEN == 0 {
                room(out.len())?;
            }
            let (x, y) = place(p)?;
            let _ = write!(out, "10\n{x}\n20\n{y}\n");
        }
        return Ok(());
    }
    let _ = write!(out, "0\nPOLYLINE\n8\n{layer}\n66\n1\n70\n{}\n10\n0\n20\n0\n30\n0\n", 8 | closed);
    for (i, p) in pts.iter().enumerate() {
        if i % OFTEN == 0 {
            room(out.len())?;
        }
        let (x, y) = place(p)?;
        let _ = write!(out, "0\nVERTEX\n8\n{layer}\n10\n{x}\n20\n{y}\n30\n{}\n70\n32\n", p.z.unwrap_or(0.0));
    }
    let _ = write!(out, "0\nSEQEND\n8\n{layer}\n");
    Ok(())
}
