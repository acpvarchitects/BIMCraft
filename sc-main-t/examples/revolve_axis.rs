//! Isolated check for a capped full revolution of a rectangle in the XZ plane.
use solidcore_ops::sweep::{Curve, revolve};
use std::f64::consts::{PI, TAU};

fn rectangle(left: f64) -> [Curve; 4] {
    let corners = [
        [left, 0.0, 0.0],
        [300.0, 0.0, 0.0],
        [300.0, 0.0, 500.0],
        [left, 0.0, 500.0],
    ];
    std::array::from_fn(|i| Curve::Line {
        start: corners[i],
        end: corners[(i + 1) % corners.len()],
    })
}

fn main() -> Result<(), String> {
    for left in [100.0_f64, 0.0, -100.0] {
        let axis = [0.0, 0.0, 1.0];
        let body = match revolve(&rectangle(left), [0.0; 3], axis, TAU, true) {
            Ok(body) => body,
            Err(error) if left < 0.0 => {
                println!("left={left} mm: crossing refused ({error})");
                continue;
            }
            Err(error) => return Err(format!("left={left} mm: control refused ({error})")),
        };
        let volume = body.volume(1e-9).map_err(|error| error.to_string())?;
        // The radial interval includes zero whenever the rectangle meets the axis.
        let swept = PI * (300.0_f64.powi(2) - left.max(0.0).powi(2)) * 500.0;
        println!("left={left} mm: volume={volume:.8}, swept={swept:.8} mm^3");
        if left < 0.0 {
            return Err(format!(
                "crossing accepted; expected refusal (swept minus returned volume: {:.8} mm^3)",
                swept - volume
            ));
        }
        if !volume.is_finite() || (volume - swept).abs() > 1e-5 * swept {
            return Err(format!("left={left} mm: control has the wrong volume"));
        }
    }
    Ok(())
}
