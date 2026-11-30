//! Dimensions and operation counters shared by the Arris and mesh facade runs.
use std::time::Duration;

pub struct Params {
    pub w: f64,
    pub d: f64,
    pub t: f64,
    pub h: f64,
    pub r_in: f64,
    pub r_out: f64,
    pub ring_h: f64,
    pub loft_a: f64,
    pub loft_r: f64,
    pub hole_r: f64,
    pub void: u8,
}

pub fn params(i: usize, void: u8) -> Params {
    Params {
        w: 1200.0 + (i % 997) as f64 * 0.37,
        d: 600.0 + (i % 13) as f64 * 3.0,
        t: 200.0 + (i % 7) as f64,
        h: 50.0 + (i % 11) as f64,
        r_in: 40.0 + (i % 5) as f64,
        r_out: 80.0 + (i % 9) as f64,
        ring_h: 150.0 + (i % 17) as f64,
        loft_a: 300.0 + (i % 19) as f64,
        loft_r: 60.0 + (i % 23) as f64,
        hole_r: 30.0 + (i % 29) as f64 * 0.5,
        void,
    }
}

#[derive(Default)]
pub struct Times {
    pub extrude: Duration,
    pub revolve: Duration,
    pub loft: Duration,
    pub boolean: Duration,
}

impl std::ops::AddAssign for Times {
    fn add_assign(&mut self, other: Self) {
        self.extrude += other.extrude;
        self.revolve += other.revolve;
        self.loft += other.loft;
        self.boolean += other.boolean;
    }
}

impl Times {
    pub fn report(&self, void: u8, calls: usize) {
        if calls == 0 {
            return;
        }
        let allocator = if cfg!(feature = "mimalloc") {
            "mimalloc"
        } else {
            "system"
        };
        let row = |name: &str, elapsed: Duration| {
            println!(
                "OPERATION {name} allocator={allocator} calls={calls} elapsed_ns={}",
                elapsed.as_nanos()
            );
        };
        row(
            if void == 2 {
                "profile_hole_extrude"
            } else {
                "extrude"
            },
            self.extrude,
        );
        row("revolve", self.revolve);
        row("loft", self.loft);
        if void == 1 {
            row("boolean_void", self.boolean);
        }
    }
}
