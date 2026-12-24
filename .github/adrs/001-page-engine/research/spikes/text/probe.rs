// The Core Text side of measure.py and probe.py. Build: rustc -O probe.rs -o PROBE
mod coretext;
use coretext::Font;
//
// Input, one request a line, tab separated:
//   m FONT SIZE TEXT          metrics, width, runs
//   w FONT SIZE WIDTH TEXT    greedy break at spaces
//   d FONT SIZE OUT.pgm TEXT  draw
// FONT is a name, "system" or a path to a font file. Output is one JSON value a line.
use std::io::BufRead;
fn font(n: &str, size: f64) -> Font {
    if n == "system" { Font::system(size) } else if n.starts_with('/') { Font::from_bytes(&std::fs::read(n).unwrap(), size) } else { Font::named(n, size) }.expect(n)
}
fn width(f: &Font, s: &str) -> f64 { f.shape(s).iter().map(|r| r.width).sum() }
fn main() {
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let p: Vec<&str> = line.split('\t').collect();
        let f = font(p[1], p[2].parse().unwrap());
        match p[0] {
            "m" => {
                let runs = f.shape(p[3]);
                let [a, d, l] = f.metrics();
                let rs: Vec<String> = runs.iter().map(|r| format!("[{:?},{},{},{:?}]", r.font.name(), r.glyphs.len(), r.width, r.font.metrics())).collect();
                println!("{{\"name\":{:?},\"ascent\":{a},\"descent\":{d},\"leading\":{l},\"width\":{},\"runs\":[{}]}}", f.name(), width(&f, p[3]), rs.join(","));
            }
            "w" => {
                let max: f64 = p[3].parse().unwrap();
                let (mut lines, mut cur) = (vec![], String::new());
                for word in p[4].split(' ') {
                    let next = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
                    if !cur.is_empty() && width(&f, &next) > max { lines.push(std::mem::replace(&mut cur, word.to_string())); } else { cur = next; }
                }
                lines.push(cur);
                println!("{:?}", lines);
            }
            _ => {
                let (w, h) = (400, 40);
                let mut buf = vec![0u8; w * h];
                f.draw(p[4], &mut buf, w, h, 5.0, 28.0);
                let mut out = format!("P5 {w} {h} 255\n").into_bytes();
                out.extend(buf);
                std::fs::write(p[3], out).unwrap();
                println!("\"drawn\"");
            }
        }
    }
}
