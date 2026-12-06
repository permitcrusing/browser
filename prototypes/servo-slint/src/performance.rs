use std::{fmt, fs, io, path::Path, time::Duration};

#[derive(Default)]
pub struct Timing {
    count: u64,
    total: Duration,
    maximum: Duration,
    over_budget: u64,
}

impl Timing {
    pub fn observe(&mut self, time: Duration) {
        self.count += 1;
        self.total += time;
        self.maximum = self.maximum.max(time);
        self.over_budget += u64::from(time > Duration::from_millis(16));
    }
}

impl fmt::Display for Timing {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mean = self.total.as_secs_f64() * 1000. / self.count.max(1) as f64;
        write!(
            out,
            "samples={} mean_ms={mean:.3} max_ms={:.3} over_16ms={}",
            self.count,
            self.maximum.as_secs_f64() * 1000.,
            self.over_budget
        )
    }
}

#[derive(Default)]
pub struct Report {
    pub engine: Timing,
    pub paint: Timing,
    pub readback: Timing,
    pub copy: Timing,
}

impl Report {
    pub fn write(&self, path: &Path) -> io::Result<()> {
        fs::write(
            path,
            format!(
                "engine {}\npaint {}\nreadback {}\ncopy {}\n",
                self.engine, self.paint, self.readback, self.copy,
            ),
        )
    }
}
