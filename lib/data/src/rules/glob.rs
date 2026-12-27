//! Gitignore-style wildcard matching (git's `wildmatch` with
//! `WM_PATHNAME`), for the static lint.

/// Whether `pat` matches all of `path` (`/`-separated): `*` and `?` stop
/// at `/`, `**` as a whole path part spans folders, `[…]` classes, `\`
/// escapes.
///
/// Runs an iterative NFA simulation in O(|pat| * |path|) time and O(|pat|)
/// memory to avoid exponential backtracking on repeated wildcards.
pub(super) fn matches(pat: &[u8], path: &[u8]) -> bool {
	let n = pat.len() + 1;
	let mut curr = vec![false; n];
	let mut next = vec![false; n];
	// Pattern indices currently consuming bytes inside a `**/` folder segment
	// (cannot exit to `rest` until a `/` is consumed).
	let mut curr_dir = vec![false; n];
	let mut next_dir = vec![false; n];
	let mut stack = Vec::new();
	curr[0] = true;

	for &byte in path {
		if expand_eps(pat, &mut curr, &mut stack) {
			return true;
		}
		let mut any = false;
		for p in 0..pat.len() {
			if curr_dir[p] {
				if byte == b'/' {
					next[p] = true;
				} else {
					next_dir[p] = true;
				}
				any = true;
			}
			if !curr[p] {
				continue;
			}
			match pat[p] {
				b'\\' if p + 1 < pat.len() => {
					if byte == pat[p + 1] {
						next[p + 2] = true;
						any = true;
					}
				},
				b'?' => {
					if byte != b'/' {
						next[p + 1] = true;
						any = true;
					}
				},
				b'*' => {
					if let Some(end) = whole_globstar_end(pat, p) {
						if end == pat.len() {
							return true;
						}
						// `**/`: consume folder bytes until `/`.
						if byte == b'/' {
							next[p] = true;
						} else {
							next_dir[p] = true;
						}
						any = true;
					} else if byte != b'/' {
						next[p] = true;
						any = true;
					}
				},
				b'[' => match class(pat, p, Some(byte)) {
					Some((true, after)) => {
						next[after] = true;
						any = true;
					},
					Some((false, _)) => {},
					None => {
						if byte == b'[' {
							next[p + 1] = true;
							any = true;
						}
					},
				},
				c => {
					if byte == c {
						next[p + 1] = true;
						any = true;
					}
				},
			}
		}
		if !any {
			return false;
		}
		std::mem::swap(&mut curr, &mut next);
		next.fill(false);
		std::mem::swap(&mut curr_dir, &mut next_dir);
		next_dir.fill(false);
	}

	if expand_eps(pat, &mut curr, &mut stack) {
		return true;
	}
	curr[pat.len()]
}

/// If `pat[p..]` begins a whole `**` path segment, returns the index right
/// after the `**`.
fn whole_globstar_end(pat: &[u8], start: usize) -> Option<usize> {
	let mut end = start;
	while end < pat.len() && pat[end] == b'*' {
		end += 1;
	}
	let whole = end - start == 2
		&& (start == 0 || pat[start - 1] == b'/')
		&& (end == pat.len() || pat[end] == b'/');
	whole.then_some(end)
}

/// Expands zero-width `*` and `**/` transitions in `curr`. Returns `true`
/// immediately if a trailing whole `**` segment is reached.
fn expand_eps(pat: &[u8], curr: &mut [bool], stack: &mut Vec<usize>) -> bool {
	stack.clear();
	for (p, &active) in curr.iter().enumerate() {
		if active && p < pat.len() && pat[p] == b'*' {
			stack.push(p);
		}
	}
	while let Some(p) = stack.pop() {
		if let Some(end) = whole_globstar_end(pat, p) {
			if end == pat.len() {
				return true;
			}
			// `**/`: match zero folders (`end + 1` skips the `/`).
			let after = end + 1;
			if after <= pat.len() && !curr[after] {
				curr[after] = true;
				if after < pat.len() && pat[after] == b'*' {
					stack.push(after);
				}
			}
		} else {
			let mut after = p;
			while after < pat.len() && pat[after] == b'*' {
				after += 1;
			}
			if !curr[after] {
				curr[after] = true;
				if after < pat.len() && pat[after] == b'*' {
					stack.push(after);
				}
			}
		}
	}
	false
}

/// The class opening at `pat[at]` against `c`: whether it matches and the
/// byte after its `]` (`None`: unterminated, so a literal `[`).
fn class(pat: &[u8], at: usize, c: Option<u8>) -> Option<(bool, usize)> {
	let mut p = at + 1;
	let negated = matches!(pat.get(p), Some(b'!' | b'^'));
	if negated {
		p += 1;
	}
	let mut hit = false;
	let mut first = true;
	loop {
		let mut lo = *pat.get(p)?;
		if lo == b']' && !first {
			break;
		}
		first = false;
		if lo == b'\\' {
			p += 1;
			lo = *pat.get(p)?;
		}
		p += 1;
		let mut hi = lo;
		if pat.get(p) == Some(&b'-') && pat.get(p + 1).is_some_and(|&b| b != b']') {
			hi = pat[p + 1];
			if hi == b'\\' {
				hi = *pat.get(p + 2)?;
				p += 1;
			}
			p += 2;
		}
		if c.is_some_and(|c| (lo..=hi).contains(&c)) {
			hit = true;
		}
	}
	let ok = c.is_some_and(|c| c != b'/') && hit != negated;
	Some((ok, p + 1))
}
