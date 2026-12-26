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
                (i + 1) % last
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

/// Match the return leg on both sides of a tip before folding a straight
/// interval. Never compare beyond the current run. The caller consumes
/// every pair we match, so a long backtrack costs one pass.
fn bent_return(points: &[Pos2], first: usize, tip: usize, axis: Vec2) -> Option<(usize, usize)> {
    let mut left = tip - 1;
    let mut right = tip + 1;
    if points[left].distance(points[right]) > TOLERANCE {
        return None;
    }
    let off_axis = |p: Pos2| axis.rot90().dot(p - points[tip]).abs() > TOLERANCE;
    let mut bent = false;
    while left > first
        && right + 1 < points.len()
        && points[left - 1].distance(points[right + 1]) <= TOLERANCE
    {
        left -= 1;
        right += 1;
        bent |= off_axis(points[left]) || off_axis(points[right]);
    }
    // A return can end between two vertices of the leading leg
    // or continue past its free endpoint, without a second matched pair.
    if left > first
        && off_axis(points[left - 1])
        && let Some(&next) = points.get(right + 1)
    {
        bent |= along(points[left], points[left - 1], next);
    }
    bent.then_some((left, right))
}

fn along(from: Pos2, toward: Pos2, next: Pos2) -> bool {
    let leg = toward - from;
    let travel = next - from;
    leg.dot(travel) > 0. && leg.normalized().rot90().dot(travel).abs() <= TOLERANCE
}

/// Follow either adjacent edge of the run we are about to paint.
/// A third pass can turn at the join or stop partway up the leading
/// leg. Resume drawing at the first edge that leaves this run.
fn covered_return(
    points: &mut [Pos2],
    first: usize,
    tip: usize,
    join: usize,
    mut end: usize,
) -> usize {
    // At a vertex both adjacent legs are available. In the middle
    // of a leg, movement in either direction is already covered.
    let mut vertex = join;
    let mut other = join;
    while let Some(&next) = points.get(end + 1) {
        let here = if other == vertex {
            points[vertex]
        } else {
            points[end]
        };
        let candidates = if other == vertex {
            [vertex.saturating_sub(1).max(first), (vertex + 1).min(tip)]
        } else {
            [vertex, other]
        };
        if let Some(hit) = candidates
            .into_iter()
            .find(|&i| points[i].distance(next) <= TOLERANCE)
        {
            vertex = hit;
            other = hit;
        } else if let Some(hit) = candidates
            .into_iter()
            .find(|&i| along(here, points[i], next))
        {
            if (points[hit] - here).dot(next - points[hit]) > 0. {
                // Clip the old part off this segment. Keep the rest
                // available for the next edge or for the new stroke.
                // The positive projection puts hit strictly closer to
                // next than here, so this step cannot cycle at one end.
                points[end] = points[hit];
                vertex = hit;
                other = hit;
                continue;
            }
            if other == vertex {
                other = hit;
            }
        } else {
            break;
        }
        end += 1;
    }
    end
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
        if let Some((left, right)) = bent_return(&points, first, i, axis) {
            let original = points[right];
            let end = covered_return(&mut points, first, i, left, right);
            if first == left && end == right && points[end] == original {
                // Keep the returning leg connected to the following corner.
                first = i;
                start_cap = cap;
                i = right;
            } else {
                // Keep the outward leg connected to the preceding corner.
                let joined = |v: usize| end < last && points[v].distance(points[end]) <= TOLERANCE;
                let from = if joined(first) { 0. } else { start_cap };
                let to = if joined(i) { 0. } else { cap };
                draw(open(points[first..=i].to_vec(), stroke, from, to));
                first = end;
                start_cap = 0.;
                i = end + 1;
            }
            continue;
        }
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
        // At low zoom both endpoints can fall within the tolerance.
        let opposite = |p: Pos2| {
            if at(p, a) && p.distance_sq(a) <= p.distance_sq(b) {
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
            if !at(end, points[first]) {
                start_cap = cap;
            }
            first = right - 1;
            points[first] = end;
            i = right;
            continue;
        }
        if first < left
            && right == last
            && let Some(end) = opposite(points[left])
        {
            let end_cap = if closed && at(end, points[last]) {
                0.
            } else {
                cap
            };
            points.truncate(left + 2);
            points[left + 1] = end;
            draw(open(points.split_off(first), stroke, start_cap, end_cap));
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

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Color32;
    use eframe::egui::pos2;

    #[test]
    fn a_subpixel_fold_keeps_its_free_dash_cap_before_a_turn() {
        let a = pos2(0., 0.);
        let b = pos2(0.05, 0.);
        for reversed in [false, true] {
            let mut path = vec![a, b, a, b, pos2(0.05, 10.)];
            if reversed {
                path.reverse();
            }
            let mut strokes = Vec::new();
            stroke_path(path, Stroke::new(2., Color32::BLACK), 1., |s| {
                strokes.push(s)
            });
            let [Shape::Path(stroke)] = strokes.as_slice() else {
                panic!("Expected a continuous corner");
            };
            assert!(stroke.points.windows(2).all(|edge| edge[0] != edge[1]));
            let bounds = eframe::egui::Rect::from_points(&stroke.points);
            assert!(
                bounds.left() <= -0.99 && bounds.bottom() >= 10.99,
                "{bounds:?}"
            );
        }
    }

    #[test]
    fn extending_a_retraced_leg_past_two_vertices_keeps_only_the_outer_caps() {
        let a = pos2(0., 0.);
        let b = pos2(12., 0.);
        let path = vec![
            pos2(0., 36.),
            pos2(0., 24.),
            a,
            b,
            pos2(12., 16.),
            b,
            a,
            pos2(0., 4.),
            pos2(0., 48.),
            pos2(-20., 48.),
        ];
        let mut strokes = Vec::new();
        stroke_path(path, Stroke::new(2., Color32::BLACK), 1., |s| {
            strokes.push(s)
        });
        let [Shape::Path(old), Shape::Path(tail)] = strokes.as_slice() else {
            panic!("Expected an outward stroke and its continuation");
        };
        assert_eq!(old.points.first(), Some(&pos2(0., 36.)));
        assert_eq!(old.points.last(), Some(&pos2(12., 17.)));
        assert_eq!(tail.points, [pos2(0., 36.), pos2(0., 48.), pos2(-21., 48.)]);
    }

    #[test]
    fn a_folded_loop_extends_its_dash_cap_at_the_free_tip() {
        let a = pos2(0., 0.);
        for reversed in [false, true] {
            let mut path = vec![
                a,
                pos2(30., 0.),
                pos2(-5., 0.),
                pos2(-5., 20.),
                pos2(0., 20.),
                a,
            ];
            if reversed {
                path.reverse();
            }
            let mut strokes = Vec::new();
            stroke_path(path, Stroke::new(2., Color32::BLACK), 1., |s| {
                strokes.push(s)
            });
            let [Shape::Path(stroke)] = strokes.as_slice() else {
                panic!("Expected one open stroke");
            };
            assert_eq!(eframe::egui::Rect::from_points(&stroke.points).right(), 31.);
            assert!(stroke.points.first() == Some(&a) || stroke.points.last() == Some(&a));
        }
    }
}
