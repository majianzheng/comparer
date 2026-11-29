// Comparer sample — right side
use std::collections::HashMap;

fn main() {
    let mut scores: HashMap<&str, u32> = HashMap::new();
    scores.insert("alice", 92);
    scores.insert("bob", 81);
    scores.insert("carol", 85);
    scores.insert("dave", 64);

    let mut total: u32 = 0;
    for (name, score) in &scores {
        println!("{name} -> {score}");
        total += *score;
    }

    let average = if scores.is_empty() { 0 } else { total / scores.len() as u32 };
    println!("average = {average}");
}
