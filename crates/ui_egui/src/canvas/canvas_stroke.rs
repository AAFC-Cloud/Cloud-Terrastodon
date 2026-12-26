use eframe::egui::Pos2;
use eframe::egui::Shape;
use eframe::egui::Stroke;
use eframe::egui::Vec2;

const TOLERANCE: f32 = 0.125;

fn reversal(prev: Vec2, next: Vec2) -> Option<Vec2> {
    if prev.dot(next) >= 0. || prev.normalized().dot(next.normalized()) > -0.9999 {
        return None;
    }
    let axis = if prev.length_sq() >= next.length_sq() {
        prev
    } else {
        -next
    }
    .normalized();
    let near = |leg: Vec2| axis.rot90().dot(leg).abs() <= TOLERANCE;
    (near(prev) && near(next)).then_some(axis)
}

/// epaint miters closed paths without a limit. Open an unsafe loop at
/// the sharp tip, keeping the original closing join. A retraced tip must
/// instead sit inside the run so its two legs can be folded together.
fn prepare_loop(points: &mut [Pos2]) -> bool {
    let last = points.len() - 1;
    let mut seam = None;
    for i in 0..last {
        let before = if i == 0 { last - 1 } else { i - 1 };
        let prev = points[i] - points[before];
        let next = points[i + 1] - points[i];
        if reversal(prev, next).is_some() {
            seam = Some(if prev.length_sq() < next.length_sq() {
                before
            } else {
                i + 1
            });
            break;
        }
        // A join whose normal is shorter than 1/4 gives a miter
        // longer than four stroke radii.
        if prev.dot(next) < 0. && prev.normalized().dot(next.normalized()) < -0.875 {
            seam = Some(i);
        }
    }
    if let Some(index) = seam {
        points[..last].rotate_left(index);
        points[last] = points[0];
        return false;
    }
    true
}

fn open(mut run: Vec<Pos2>, stroke: Stroke, start: f32, end: f32) -> Shape {
    let last = run.len() - 1;
    let from = run[0] - run[1];
    let to = run[last] - run[last - 1];
    run[0] += from.normalized() * start;
    run[last] += to.normalized() * end;
    Shape::line(run, stroke)
}

/// Paint a continuous run once. A return along the same path must not
/// darken translucent strokes. Preserve visible bends and join an adjacent
/// leg to its folded interval, extending dash caps only at free ends.
pub(super) fn stroke_path(
    mut points: Vec<Pos2>,
    stroke: Stroke,
    cap: f32,
    mut draw: impl FnMut(Shape),
) {
    points.dedup();
    if points.len() < 2 {
        if let Some(&p) = points.first() {
            draw(Shape::circle_filled(p, stroke.width * 0.5, stroke.color));
        }
        return;
    }
    // A complete out-and-back may retrace several bends. Each successful
    // pass halves the number of edges before we handle partial returns.
    while points.len() % 2 == 1 {
        let mid = points.len() / 2;
        if points[..mid].iter().ne(points[mid + 1..].iter().rev()) {
            break;
        }
        points.truncate(mid + 1);
    }
    let last = points.len() - 1;
    let closed = last >= 3 && points[0] == points[last];
    if closed && prepare_loop(&mut points) {
        points.pop();
        draw(Shape::closed_line(points, stroke));
        return;
    }

    let mut first = 0;
    let mut i = 1;
    let mut start_cap = if closed { 0. } else { cap };
    while i < last {
        let tip = points[i];
        let Some(axis) = reversal(tip - points[i - 1], points[i + 1] - tip) else {
            i += 1;
            continue;
        };
        let near = |p: Pos2| axis.rot90().dot(p - tip).abs() <= TOLERANCE;
        let (mut left, mut right) = (i - 1, i + 1);
        while left > first && near(points[left - 1]) {
            left -= 1;
        }
        while right < last && near(points[right + 1]) {
            right += 1;
        }
        let (mut low, mut high) = (0_f32, 0_f32);
        for p in &points[left..=right] {
            let t = axis.dot(*p - tip);
            low = low.min(t);
            high = high.max(t);
        }
        let a = tip + axis * low;
        let b = tip + axis * high;
        let at = |p: Pos2, q: Pos2| p.distance(q) <= TOLERANCE;
        let opposite = |p| {
            if at(p, a) {
                Some(b)
            } else if at(p, b) {
                Some(a)
            } else {
                None
            }
        };
        if left == first
            && right < last
            && let Some(end) = opposite(points[right])
        {
            first = right - 1;
            points[first] = end;
            i = right;
            continue;
        }
        if first < left
            && right == last
            && let Some(end) = opposite(points[left])
        {
            points.truncate(left + 2);
            points[left + 1] = end;
            draw(open(points.split_off(first), stroke, start_cap, cap));
            return;
        }

        if first < left {
            draw(open(points[first..=left].to_vec(), stroke, start_cap, 0.));
        }
        let extension = |p| {
            if (first < left && at(p, points[left])) || (right < last && at(p, points[right])) {
                0.
            } else {
                cap
            }
        };
        draw(Shape::line_segment(
            [a - axis * extension(a), b + axis * extension(b)],
            stroke,
        ));
        start_cap = 0.;
        first = right;
        i = right + 1;
    }
    if first < last {
        let run = if first == 0 {
            points
        } else {
            points.split_off(first)
        };
        draw(open(run, stroke, start_cap, if closed { 0. } else { cap }));
    }
}
