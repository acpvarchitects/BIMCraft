//! Keep a wall's linked images in place when a split gives the far end a new host.

use super::{FaceId, FaceImage, Guid, Model, P2, fit};
use crate::geom;
use crate::model::{Element, TOL};

fn footprint(a: &FaceImage) -> Option<[P2; 4]> {
    let (w, h) = a.picture.as_ref()?.size();
    let t = fit(&a.controls).ok()?;
    let (w, h) = (w as f64, h as f64);
    Some([t.uv(P2(0.0, 0.0))?, t.uv(P2(w, 0.0))?, t.uv(P2(w, h))?, t.uv(P2(0.0, h))?])
}

/// Top and bottom faces have their charts in world plan coordinates. A finite homography
/// maps the rectangle to a convex quadrilateral, so four half-plane clips suffice.
fn overlaps(m: &Model, host: Guid, face: FaceId, photo: &[P2; 4]) -> bool {
    let sign = geom::area(photo).signum();
    m.face_chart(host, face).is_some_and(|chart| {
        chart.outline.into_iter().any(|ring| {
            let clipped = geom::ring_edges(photo).fold(ring, |r, (a, b)| geom::clip(&r, |p| sign * (b - a).cross(p - a)));
            geom::area(&clipped).abs() > TOL * TOL
        })
    })
}

pub(crate) fn split_wall(m: &mut Model, first: Guid, second: Guid, at: f64) {
    for id in m.rare("faceimage") {
        let Some(Element::FaceImage(a)) = m.elements.get(id) else { continue };
        if a.host != first {
            continue;
        }
        let side = matches!(a.face, FaceId::Exterior | FaceId::Interior);
        let (here, there) = match a.face {
            FaceId::Start | FaceId::Side(_) => continue,
            FaceId::End => (false, true),
            // Without the file the extent is unknown. Keep both clipped placements so that
            // restoring the sidecar can recover the complete image on the two wall parts.
            face => match footprint(a) {
                Some(ring) if side => (ring.iter().any(|q| q.0 < at - TOL), ring.iter().any(|q| q.0 > at + TOL)),
                Some(ring) => (overlaps(m, first, face, &ring), overlaps(m, second, face, &ring)),
                None => (true, true),
            },
        };
        if !there {
            continue;
        }
        let mut next = a.clone();
        next.host = second;
        if side {
            for pair in &mut next.controls {
                pair.uv.0 -= at;
            }
        }
        if here {
            m.insert(Element::FaceImage(next));
        } else if let Some(Element::FaceImage(existing)) = m.elements.get_mut(id) {
            *existing = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{engine::Session, face::FaceId, model::Element};
    use serde_json::json;

    #[test]
    fn face_image_split_tracks_the_end_and_shares_an_image_crossing_the_cut() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Session::new();
        s.execute("save", &json!({"path":dir.path().join("split.bimcraft")})).unwrap();
        tiny_skia::Pixmap::new(32, 16).unwrap().save_png(dir.path().join("band.png")).unwrap();
        let wall = s.execute("wall", &json!({"points":[[0,0],[4000,0]],"height":3000})).unwrap()["ids"][0].as_u64().unwrap();
        for (face, u) in [("interior", 2500), ("exterior", 1800), ("end", 0)] {
            s.execute(
                "face_image",
                &json!({"host":wall,"face":face,"path":"band.png",
                "controls":[{"pixel":[0,0],"uv":[u,700]},{"pixel":[32,0],"uv":[u+400,700]}]}),
            )
            .unwrap();
        }
        let other = s.execute("split", &json!({"id":wall,"at":[2000,0]})).unwrap()["ids"][1].as_u64().unwrap();
        let placements = |s: &Session| {
            s.model
                .elements
                .iter()
                .filter_map(|(_, e)| {
                    let Element::FaceImage(a) = e else { return None };
                    assert!(a.conflict(&s.model).is_none());
                    Some((s.model.elements.id(a.host).unwrap(), a.face, a.controls[0].uv.0))
                })
                .collect::<Vec<_>>()
        };
        let photos = placements(&s);
        assert_eq!(photos.len(), 4);
        assert!(photos.contains(&(wall, FaceId::Exterior, 1800.0)));
        assert!(photos.contains(&(other, FaceId::Exterior, -200.0)));
        assert!(photos.contains(&(other, FaceId::Interior, 500.0)));
        assert!(photos.contains(&(other, FaceId::End, 0.0)));
        s.execute("undo", &json!({})).unwrap();
        let undo = placements(&s);
        assert_eq!(undo.len(), 3);
        assert!(undo.iter().all(|(host, _, _)| *host == wall));
    }
}
