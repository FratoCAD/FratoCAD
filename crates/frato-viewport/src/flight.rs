//! A short movement from one view to another. The camera it gives is the one that is drawn and that
//! input is measured with, so whoever clicks meets what is seen, and a turn or a zoom takes over at
//! any moment.

use frato_geom::DVec2;

use crate::camera::Camera;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Flight {
    from: Camera,
    pub to: Camera,
    /// Set by the first frame, so that a slow frame before it does not shorten the movement.
    started: Option<f64>,
    shown: Camera,
}

impl Flight {
    pub fn new(from: Camera, to: Camera) -> Self {
        Self {
            from,
            to,
            started: None,
            shown: from,
        }
    }

    /// The view has another shape now, see [`Camera::shape_to`].
    pub fn shape_to(&mut self, size: DVec2) {
        for camera in [&mut self.from, &mut self.to, &mut self.shown] {
            camera.shape_to(size);
        }
    }

    /// The camera at a time in seconds and whether the movement goes on. `None` if `camera` is no
    /// longer the one this movement gave last: then somebody else has taken over.
    pub fn at(&mut self, camera: &Camera, now: f64, seconds: f64) -> Option<(Camera, bool)> {
        if *camera != self.shown {
            return None;
        }
        let started = *self.started.get_or_insert(now);
        let share = (now - started) / seconds;
        if !(0.0..1.0).contains(&share) {
            return Some((self.to, false));
        }
        // Starts and ends gently.
        self.shown = Camera::between(&self.from, &self.to, share * share * (3.0 - 2.0 * share));
        Some((self.shown, true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use frato_geom::DVec3;

    #[test]
    fn a_movement_is_short_turns_the_short_way_and_gives_way() {
        let from = Camera {
            target: DVec3::ZERO,
            distance: 1000.0,
            yaw: 3.0,
            pitch: 0.0,
            ..Camera::default()
        };
        let to = Camera {
            target: DVec3::X * 100.0,
            distance: 4000.0,
            yaw: -3.0,
            pitch: 1.0,
            ..from
        };
        let mut flight = Flight::new(from, to);
        assert_eq!(flight.at(&from, 50.0, 0.2), Some((from, true)));
        // Half the time is half the way: twice the distance (1000 * 2 * 2 = 4000), and over the
        // half turn, which lies 0.1416 beyond 3.0.
        let (half, goes_on) = flight.at(&from, 50.1, 0.2).unwrap();
        assert!(goes_on);
        assert!((half.distance - 2000.0).abs() < 1e-6);
        assert!((half.target.x - 50.0).abs() < 1e-9 && (half.pitch - 0.5).abs() < 1e-9);
        assert!((half.yaw - std::f64::consts::PI).abs() < 1e-9);
        assert_eq!(flight.at(&half, 50.3, 0.2), Some((to, false)));
        // Somebody has moved the camera in the meantime.
        let mut flight = Flight::new(from, to);
        assert_eq!(flight.at(&half, 50.0, 0.2), None);
    }
}
