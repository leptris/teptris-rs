//! Streaming writer tier (teptris-rs#127): `dump_with` (the in-memory
//! serializer) against the streaming `Writer` over the same document
//! with the toml-rb preset, into an in-memory `Vec` (the like-for-like
//! cell) and into a counting `NullSink` (the streaming floor that never
//! keeps the output).
//!
//!   cargo bench --bench writer_tier -- reps

use std::io::{self, Write};
use std::time::Instant;

use teptris::{dump_with, EmitOptions, Table, Value, Writer};

fn best_of<F: FnMut()>(mut f: F, reps: u32) -> f64 {
    f(); // warmup
    let mut best = f64::INFINITY;
    for _ in 0..reps {
        let t0 = Instant::now();
        f();
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        if ms < best {
            best = ms;
        }
    }
    best
}

struct NullSink(u64);

impl Write for NullSink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0 += buf.len() as u64;
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn row(i: usize) -> Table {
    Table::from_entries(vec![
        (
            "name".to_string(),
            Value::String(format!("item-{i}\nline \"quoted\"")),
        ),
        ("value".to_string(), Value::Integer(i as i64)),
        ("score".to_string(), Value::Float(i as f64 * 1e-5)),
        (
            "tags".to_string(),
            Value::Array(vec![Value::String("a".into()), Value::String("b".into())]),
        ),
    ])
}

fn doc(rows: usize) -> Value {
    let section = Table::from_entries(
        (0..rows)
            .map(|i| (format!("row{i}"), Value::Table(row(i))))
            .collect(),
    );
    let aot = (0..rows)
        .map(|i| {
            Value::Table(Table::from_entries(vec![
                ("id".to_string(), Value::Integer(i as i64)),
                ("label".to_string(), Value::String(format!("label {i}"))),
            ]))
        })
        .collect();
    Value::Table(Table::from_entries(vec![
        (
            "title".to_string(),
            Value::String("streaming writer tier".into()),
        ),
        ("ratio".to_string(), Value::Float(1e15)),
        (
            "big".to_string(),
            Value::RawNumber("900719925474099312345678901234567890".into()),
        ),
        ("dec".to_string(), Value::RawNumber("0.15e1".into())),
        ("flag".to_string(), Value::Boolean(true)),
        ("section".to_string(), Value::Table(section)),
        ("items".to_string(), Value::Array(aot)),
    ]))
}

fn main() {
    let reps: u32 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(40);
    let opts = EmitOptions::toml_rb();
    println!("rows   bytes  dump_with(ms)  writer_vec(ms)  writer_null(ms)  w_vec/dump");
    for rows in [16usize, 128, 1024] {
        let v = doc(rows);
        let bytes = dump_with(&v, &opts).unwrap().len();
        let dump_ms = best_of(
            || {
                std::hint::black_box(dump_with(&v, &opts).unwrap());
            },
            reps,
        );
        let writer_vec_ms = best_of(
            || {
                let mut w = Writer::with_options(Vec::with_capacity(bytes), &opts).unwrap();
                w.write_value(&v).unwrap();
                std::hint::black_box(w.finish().unwrap());
            },
            reps,
        );
        let writer_null_ms = best_of(
            || {
                let mut w = Writer::with_options(NullSink(0), &opts).unwrap();
                w.write_value(&v).unwrap();
                std::hint::black_box(w.finish().unwrap().0);
            },
            reps,
        );
        println!(
            "{rows:>4} {bytes:>7} {dump_ms:>14.3} {writer_vec_ms:>15.3} {writer_null_ms:>16.3} {:>9.2}",
            writer_vec_ms / dump_ms
        );
    }
}
