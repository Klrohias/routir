use super::{json, Data, HashMap, Node, Rule};

pub(crate) fn describe_rows(mut rows: Data) -> Data {
    let mut cache = HashMap::new();
    for row in rows.as_array_mut().into_iter().flatten() {
        let item = if row.get("detail").is_some() {
            &mut row["detail"]
        } else {
            row
        };
        if let Some(source) = item["expression"].as_str().filter(|s| !s.is_empty()) {
            let description = cache
                .entry(source.to_owned())
                .or_insert_with(|| describe(source));
            item["price_breakdown"] = description.clone();
        }
    }
    rows
}

pub(crate) fn describe(source: &str) -> Data {
    let Ok(rule) = Rule::new(source, Default::default()) else {
        return Data::Null;
    };
    let mut tiers = Vec::new();
    if collect(&rule.root, &mut vec![], &mut tiers, 1., false).is_none() {
        return Data::Null;
    }
    json!(tiers)
}

fn literal(node: &Node) -> Option<f64> {
    match node {
        Node::Literal(value) => value.as_f64(),
        _ => None,
    }
}

fn rates(node: &Node, scale: f64, out: &mut HashMap<String, f64>) -> Option<()> {
    let (key, value) = match node {
        Node::Var(key) => (key.as_str(), scale),
        Node::Literal(value) => ("request", value.as_f64()? * scale / 1e6),
        Node::Call(op, args) => match (op.as_str(), args.as_slice()) {
            ("fixed", [amount]) => ("request", literal(amount)? * scale),
            ("+", [left, right]) => {
                rates(left, scale, out)?;
                return rates(right, scale, out);
            }
            ("*", [left, right]) => {
                if let Some(factor) = literal(left) {
                    return rates(right, scale * factor, out);
                }
                return rates(left, scale * literal(right)?, out);
            }
            ("/", [left, right]) => return rates(left, scale / literal(right)?, out),
            _ => return None,
        },
        _ => return None,
    };
    let total = out.entry(key.to_owned()).or_default();
    *total += if key == "image_count" {
        value / 1e6
    } else {
        value
    };
    total.is_finite().then_some(())
}

fn collect(
    node: &Node,
    path: &mut Vec<Data>,
    tiers: &mut Vec<Data>,
    scale: f64,
    per_image: bool,
) -> Option<()> {
    match node {
        Node::If(parts) => {
            let Node::Call(op, args) = &parts[0] else {
                return None;
            };
            let [Node::Var(field), Node::Literal(value)] = args.as_slice() else {
                return None;
            };
            let inverse = match op.as_str() {
                "<" => ">=",
                "<=" => ">",
                ">" => "<=",
                ">=" => "<",
                "==" => "!=",
                "!=" => "==",
                _ => return None,
            };
            for (branch, operator) in [(&parts[1], op.as_str()), (&parts[2], inverse)] {
                path.push(json!({"field":field,"op":operator,"value":value.as_f64()?}));
                collect(branch, path, tiers, scale, per_image)?;
                path.pop();
            }
        }
        Node::Call(op, args) if op == "*" => {
            if !per_image && matches!(&args[1],Node::Var(key) if key=="image_count") {
                return collect(&args[0], path, tiers, scale, true);
            }
            return collect(&args[0], path, tiers, scale * literal(&args[1])?, per_image);
        }
        Node::Call(op, args) if op == "tier" => {
            let Node::Literal(name) = &args[0] else {
                return None;
            };
            let mut prices = HashMap::new();
            rates(&args[1], scale, &mut prices)?;
            if per_image {
                if prices.len() != 1 {
                    return None;
                }
                let amount = prices.remove("request")?;
                prices.insert("image_count".into(), amount);
            }
            tiers.push(json!({"name":name,"conditions":path,"rates":prices}));
        }
        _ => return None,
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn price_units_and_dynamic_fallback() {
        assert_eq!(
            describe(r#"tier("base", p * 2.5 + c * 15 + cr * 0.25)"#)[0]["rates"],
            json!({"p":2.5,"c":15.0,"cr":0.25})
        );
        assert_eq!(
            describe(r#"tier("request", fixed(0.01))"#)[0]["rates"]["request"],
            0.01
        );
        assert_eq!(
            describe(r#"tier("image", fixed(0.04)) * image_count"#)[0]["rates"]["image_count"],
            0.04
        );
        assert!(describe(r#"tier("dynamic", p * c)"#).is_null());
    }

    #[test]
    fn tier_paths() {
        let tiers = describe(r#"len <= 272000 ? tier("standard", p*10) : tier("long", 20*p)"#);
        assert_eq!(tiers[0]["conditions"][0]["op"], "<=");
        assert_eq!(tiers[1]["conditions"][0]["op"], ">");
        assert_eq!(tiers[1]["rates"]["p"], 20.0);
    }
}
