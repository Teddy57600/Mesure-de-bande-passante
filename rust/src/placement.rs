//! Placement de la fenêtre : accrochage aux bords de la zone utilisable de l'écran.
//! Toutes les coordonnées sont des pixels physiques, origines négatives comprises.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Bounds {
    pub fn new(left: i32, top: i32, width: i32, height: i32) -> Self {
        Self { left, top, right: left + width, bottom: top + height }
    }

    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

/// Garde la fenêtre dans la zone utilisable, sans accrochage.
pub fn clamp_into(bounds: Bounds, area: Bounds) -> Bounds {
    let right = area.left.max(area.right - bounds.width());
    let bottom = area.top.max(area.bottom - bounds.height());
    Bounds::new(bounds.left.clamp(area.left, right), bounds.top.clamp(area.top, bottom), bounds.width(), bounds.height())
}

/// Garde la fenêtre dans la zone utilisable et la colle à un bord situé à moins de `distance`.
pub fn snap(bounds: Bounds, area: Bounds, distance: i32) -> Bounds {
    let right = area.left.max(area.right - bounds.width());
    let bottom = area.top.max(area.bottom - bounds.height());
    let mut x = bounds.left.clamp(area.left, right);
    let mut y = bounds.top.clamp(area.top, bottom);
    if x - area.left <= distance {
        x = area.left;
    } else if right - x <= distance {
        x = right;
    }
    if y - area.top <= distance {
        y = area.top;
    } else if bottom - y <= distance {
        y = bottom;
    }
    Bounds::new(x, y, bounds.width(), bounds.height())
}

/// Point de prise du déplacement : la référence reste la même pendant tout le geste,
/// pour que l'accrochage n'efface jamais les petits mouvements de la souris.
#[derive(Default)]
pub struct WindowDrag {
    grab: Option<(i32, i32)>,
}

impl WindowDrag {
    pub fn begin(&mut self, pointer: (i32, i32), bounds: Bounds) {
        self.grab = Some((pointer.0 - bounds.left, pointer.1 - bounds.top));
    }

    pub fn end(&mut self) {
        self.grab = None;
    }

    pub fn bounds_at(&self, pointer: (i32, i32), proposed: Bounds) -> Bounds {
        match self.grab {
            Some((dx, dy)) => Bounds::new(pointer.0 - dx, pointer.1 - dy, proposed.width(), proposed.height()),
            None => proposed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Bounds = Bounds { left: 0, top: 0, right: 1920, bottom: 1040 };

    #[test]
    fn accroche_aux_quatre_bords() {
        assert_eq!(snap(Bounds::new(6, 300, 322, 174), AREA, 8), Bounds::new(0, 300, 322, 174));
        assert_eq!(snap(Bounds::new(1592, 300, 322, 174), AREA, 8), Bounds::new(1598, 300, 322, 174));
        assert_eq!(snap(Bounds::new(500, 7, 322, 174), AREA, 8), Bounds::new(500, 0, 322, 174));
        assert_eq!(snap(Bounds::new(500, 860, 322, 174), AREA, 8), Bounds::new(500, 866, 322, 174));
    }

    #[test]
    fn libre_au_dela_de_la_distance() {
        let free = Bounds::new(9, 300, 322, 174);
        assert_eq!(snap(free, AREA, 8), free);
    }

    #[test]
    fn reste_dans_la_zone_utilisable() {
        assert_eq!(snap(Bounds::new(-50, 2000, 322, 174), AREA, 8), Bounds::new(0, 866, 322, 174));
        assert_eq!(clamp_into(Bounds::new(5000, -30, 322, 174), AREA), Bounds::new(1598, 0, 322, 174));
    }

    #[test]
    fn ecran_a_origine_negative() {
        let left_screen = Bounds { left: -2560, top: 0, right: 0, bottom: 1400 };
        assert_eq!(snap(Bounds::new(-2555, 100, 322, 174), left_screen, 8), Bounds::new(-2560, 100, 322, 174));
        assert_eq!(snap(Bounds::new(-326, 100, 322, 174), left_screen, 8), Bounds::new(-322, 100, 322, 174));
    }

    #[test]
    fn fenetre_plus_grande_que_la_zone() {
        let small = Bounds { left: 0, top: 0, right: 200, bottom: 100 };
        assert_eq!(snap(Bounds::new(40, 40, 322, 174), small, 8), Bounds::new(0, 0, 322, 174));
    }

    #[test]
    fn le_point_de_prise_reste_la_reference() {
        let mut drag = WindowDrag::default();
        let proposed = Bounds::new(0, 0, 322, 174);
        assert_eq!(drag.bounds_at((500, 500), proposed), proposed);
        drag.begin((110, 220), Bounds::new(100, 200, 322, 174));
        assert_eq!(drag.bounds_at((115, 220), proposed), Bounds::new(105, 200, 322, 174));
        // Accroché à gauche, un petit mouvement de plus doit finir par détacher la fenêtre.
        assert_eq!(snap(drag.bounds_at((19, 220), proposed), AREA, 8), Bounds::new(9, 200, 322, 174));
        assert_eq!(snap(drag.bounds_at((18, 220), proposed), AREA, 8), Bounds::new(0, 200, 322, 174));
        drag.end();
        assert_eq!(drag.bounds_at((500, 500), proposed), proposed);
    }
}
