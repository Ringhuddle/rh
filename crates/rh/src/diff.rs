//! A line diff, for `rh apply` to show what a call flow change does.
//!
//! Call flows are at most ten numbers in a few steps, so the plain
//! longest-common-subsequence table is small enough to build outright.

/// One line of a diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line<'a> {
    Same(&'a str),
    Removed(&'a str),
    Added(&'a str),
}

/// The lines of `old` and `new`, in order, each kept, removed or added.
pub fn lines<'a>(old: &'a str, new: &'a str) -> Vec<Line<'a>> {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    // lcs[i][j]: the longest common subsequence of a[i..] and b[j..].
    let mut lcs = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            lcs[i][j] = if a[i] == b[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            out.push(Line::Same(a[i]));
            i += 1;
            j += 1;
        } else if lcs[i + 1][j] >= lcs[i][j + 1] {
            out.push(Line::Removed(a[i]));
            i += 1;
        } else {
            out.push(Line::Added(b[j]));
            j += 1;
        }
    }
    out.extend(a[i..].iter().map(|l| Line::Removed(l)));
    out.extend(b[j..].iter().map(|l| Line::Added(l)));
    out
}

/// The diff as text: `-` removed, `+` added, two spaces kept.
pub fn render(diff: &[Line<'_>]) -> String {
    let mut out = String::new();
    for line in diff {
        let (mark, text) = match line {
            Line::Same(t) => (' ', t),
            Line::Removed(t) => ('-', t),
            Line::Added(t) => ('+', t),
        };
        out.push(mark);
        out.push(' ');
        out.push_str(text);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use Line::*;

    #[test]
    fn a_changed_line_is_removed_then_added_and_the_rest_kept() {
        let old = "# Step 1 (simultaneous, 20s)\n+14155550101\n+14155550102\n";
        let new = "# Step 1 (simultaneous, 20s)\n+14155550101 (Desk)\n+14155550102\n+14155550103\n";
        assert_eq!(
            lines(old, new),
            [
                Same("# Step 1 (simultaneous, 20s)"),
                Removed("+14155550101"),
                Added("+14155550101 (Desk)"),
                Same("+14155550102"),
                Added("+14155550103"),
            ]
        );
    }

    #[test]
    fn from_or_to_nothing_is_all_added_or_all_removed() {
        assert_eq!(lines("", "a\nb"), [Added("a"), Added("b")]);
        assert_eq!(lines("a\nb", ""), [Removed("a"), Removed("b")]);
        assert!(lines("a\nb\n", "a\nb").iter().all(|l| matches!(l, Same(_))));
    }

    #[test]
    fn rendering_marks_each_line() {
        assert_eq!(
            render(&[Same("a"), Removed("b"), Added("c")]),
            "  a\n- b\n+ c\n"
        );
    }
}
