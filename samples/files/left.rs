// Comparer sample — left side
use std::collections::HashMap;

fn main() {
    let mut scores: HashMap<&str, u32> = HashMap::new();
    scores.insert("alice", 92);
    scores.insert("bob", 78);
    scores.insert("carol", 85);

    let mut total = 0;
    for (name, score) in &scores {
        println!("{name} => {score}");
        total += score;
    }

    let average = total / scores.len() as u32;
    println!("average = {average}");
}
