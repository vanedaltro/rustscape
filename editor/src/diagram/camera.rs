//! Which part of a diagram is on the screen.

use super::{Area, Spot};

/// Pixels for a step of the grid.
const NEAREST: f32 = 60.0;
const FARTHEST: f32 = 2.0;
/// Where a diagram is easy to read. Nothing is shown larger without a wish.
const USUAL: f32 = 13.0;

/// Turns steps of the grid into pixels from the corner of the canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub zoom: f32,
    /// Where the corner of the grid is, in pixels.
    pub pan: Spot,
}

impl Default for Camera {
    fn default() -> Self {
        Self { zoom: USUAL, pan: (40.0, 40.0) }
    }
}

impl Camera {
    /// The place in the diagram below a pixel.
    pub fn grid(&self, (x, y): Spot) -> Spot {
        ((x - self.pan.0) / self.zoom, (y - self.pan.1) / self.zoom)
    }

    /// Moves the picture by pixels.
    pub fn pan_by(&mut self, (x, y): Spot) {
        self.pan = (self.pan.0 + x, self.pan.1 + y);
    }

    /// Makes everything larger by a factor. What is at the pixel `at` stays there.
    pub fn zoom_at(&mut self, at: Spot, factor: f32) {
        let (x, y) = self.grid(at);
        self.zoom = (self.zoom * factor).clamp(FARTHEST, NEAREST);
        self.pan = (at.0 - x * self.zoom, at.1 - y * self.zoom);
    }

    /// Shows an area in the middle of a canvas with this size, in pixels.
    pub fn fit(&mut self, area: Area, (width, height): Spot) {
        const EDGE: f32 = 36.0;
        let (wide, high) = ((area.right - area.left).max(1.0), (area.bottom - area.top).max(1.0));
        let free = ((width - 2.0 * EDGE).max(40.0), (height - 2.0 * EDGE).max(40.0));
        self.zoom = (free.0 / wide).min(free.1 / high).clamp(FARTHEST, USUAL);
        let middle = (f32::midpoint(area.left, area.right), f32::midpoint(area.top, area.bottom));
        self.pan = (width / 2.0 - middle.0 * self.zoom, height / 2.0 - middle.1 * self.zoom);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Spot, b: Spot) -> bool {
        (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3
    }

    #[test]
    fn the_place_below_the_mouse_stays() {
        let mut camera = Camera::default();
        let at = (321.0, 123.0);
        let before = camera.grid(at);
        camera.zoom_at(at, 1.7);
        assert!(near(camera.grid(at), before));
        camera.zoom_at(at, 1e9);
        assert_eq!(camera.zoom, NEAREST);
        assert!(near(camera.grid(at), before));
    }

    #[test]
    fn everything_fits() {
        let mut camera = Camera::default();
        camera.fit(Area { left: -10.0, top: -5.0, right: 90.0, bottom: 45.0 }, (1000.0, 600.0));
        assert!(near(camera.grid((500.0, 300.0)), (40.0, 20.0)));
        let (corner, other) = (camera.grid((0.0, 0.0)), camera.grid((1000.0, 600.0)));
        assert!(corner.0 < -10.0 && corner.1 < -5.0 && other.0 > 90.0 && other.1 > 45.0);
        camera.fit(Area { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 }, (1000.0, 600.0));
        assert_eq!(camera.zoom, USUAL);
    }
}
