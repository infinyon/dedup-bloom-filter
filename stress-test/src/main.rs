use mimalloc::MiMalloc;

#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;

use std::time::Instant;

use dedup_filter::{Filter, FilterConfig};
use fluvio_smartmodule::{Record, RecordData};

const NUM_RECORDS: usize = 10_000_000;

fn main() {
    let mut filter = Filter::new(FilterConfig {
        num_records: NUM_RECORDS.try_into().unwrap(),
        age: None,
        num_frames: 8.try_into().unwrap(),
    });

    let start = Instant::now();

    for i in 0..NUM_RECORDS {
        filter.insert_record(&record(i));
    }

    println!("built filter in {}ms", start.elapsed().as_millis());

    println!("enter a number to insert into the filter");

    let mut buffer = String::new();
    let stdin = std::io::stdin();
    loop {
        stdin.read_line(&mut buffer).unwrap();

        match buffer.trim().parse::<usize>() {
            Ok(num) => {
                let record = record(num);
                let start = Instant::now();
                let res = filter.insert_record(&record);
                println!("res={};time={}ms;", res, start.elapsed().as_millis());
            }
            Err(e) => {
                eprintln!("not a number: {}", e);
            }
        }

        buffer.clear();
    }
}

fn record(value: usize) -> Record {
    let key = value.to_be_bytes().repeat(4);

    let data = RecordData::from(key.as_slice());
    Record::new_key_value(key, data)
}
