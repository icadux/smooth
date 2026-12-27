//! Going back and forth between two outputs with one click.

/// One of the two outputs; the name is kept to say which one is missing.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Output {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Next {
    /// Which two is not known yet.
    Choose,
    /// It is not plugged in.
    Missing(String),
    To(String),
}

/// Where a click leads. `present`: the outputs Windows has right now.
pub fn next(pair: &[Output], now: &str, present: &[&str]) -> Next {
    let [a, b] = pair else { return Next::Choose };
    let to = if a.id == now { b } else { a };
    if present.contains(&to.id.as_str()) {
        Next::To(to.id.clone())
    } else {
        Next::Missing(to.name.clone())
    }
}

/// Add an output to the two, or take it out. The one added first makes room.
pub fn toggle(pair: &mut Vec<Output>, o: Output) {
    if pair.iter().any(|p| p.id == o.id) {
        pair.retain(|p| p.id != o.id);
    } else {
        pair.push(o);
        if pair.len() > 2 {
            pair.remove(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn o(id: &str) -> Output {
        Output { id: id.into(), name: format!("name {id}") }
    }
    #[test]
    fn one_click_goes_to_the_other() {
        let pair = [o("desk"), o("head")];
        let all = ["desk", "head", "tv"];
        assert_eq!(next(&pair, "desk", &all), Next::To("head".into()));
        assert_eq!(next(&pair, "head", &all), Next::To("desk".into()));
        assert_eq!(next(&pair, "tv", &all), Next::To("desk".into()));
        assert_eq!(next(&pair, "desk", &["desk"]), Next::Missing("name head".into()));
        assert_eq!(next(&pair[..1], "desk", &all), Next::Choose);
    }
    #[test]
    fn there_are_never_more_than_two() {
        let mut v = vec![];
        for id in ["a", "b", "c"] {
            toggle(&mut v, o(id));
        }
        assert_eq!(v, [o("b"), o("c")]);
        toggle(&mut v, o("b"));
        assert_eq!(v, [o("c")]);
    }
}
