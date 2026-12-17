use facet::Facet;
#[derive(Debug, Clone, PartialEq, Facet, Copy)]
#[repr(u8)]
pub enum AreaConstraint {
    Fill(u16),
    Percentage(u16),
    Length(u32),
    Min(u32),
    Max(u32),
}
cloud_terrastodon_registry::register_thing!(AreaConstraint);
/// Reserve fixed requests in input order. Share remaining units by cumulative
/// weight, redistributing capped shares. Min participates after its reservation.
pub fn resolve_area_constraints(total: u32, constraints: &[AreaConstraint]) -> Vec<u32> {
    use AreaConstraint::*;
    let mut left = total;
    let mut sizes: Vec<_> = constraints
        .iter()
        .map(|c| {
            let n = match *c {
                Length(n) | Min(n) => n,
                Percentage(p) => (u64::from(total) * u64::from(p.min(100)) / 100) as u32,
                _ => 0,
            }
            .min(left);
            left -= n;
            n
        })
        .collect();
    while left > 0 {
        let weight = |c: &AreaConstraint, size: u32| match *c {
            Fill(w) => u64::from(w),
            Min(_) => 1,
            Max(n) if size < n => 1,
            _ => 0,
        };
        let sum: u64 = constraints
            .iter()
            .zip(&sizes)
            .map(|(c, n)| weight(c, *n))
            .sum();
        if sum == 0 {
            break;
        }
        let budget = u64::from(left);
        let mut cumulative = 0;
        for (c, n) in constraints.iter().zip(&mut sizes) {
            let prev = cumulative;
            cumulative += weight(c, *n);
            let mut take = (budget * cumulative / sum - budget * prev / sum) as u32;
            if let Max(cap) = *c {
                take = take.min(cap - *n)
            }
            *n += take;
            left -= take;
        }
    }
    sizes
}
#[test]
fn bounded_shares() {
    use AreaConstraint::*;
    assert_eq!(
        resolve_area_constraints(100, &[Length(10), Percentage(20), Min(10), Max(3), Fill(2)]),
        [10, 20, 29, 3, 38]
    );
    assert_eq!(
        resolve_area_constraints(8, &[Min(6), Length(9), Fill(1)]),
        [6, 2, 0]
    );
}
