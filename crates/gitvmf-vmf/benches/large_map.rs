//! Benchmarks on a large map generated in memory, so no big file has to be
//! stored in the repository.

use std::fmt::Write;
use std::hint::black_box;
use std::time::Duration;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use gitvmf_vmf::Document;

/// World brushes in the generated map. With the entities below this gives
/// a file of about 40 MB, the size of a large real map.
const SOLIDS: usize = 24_000;
const ENTITIES: usize = 3_000;

fn generate_map() -> Vec<u8> {
    let mut out = String::with_capacity(SOLIDS * 2_000 + ENTITIES * 400);
    out.push_str(concat!(
        "versioninfo\r\n{\r\n\t\"editorversion\" \"400\"\r\n\t\"editorbuild\" \"9540\"\r\n",
        "\t\"mapversion\" \"1\"\r\n\t\"formatversion\" \"100\"\r\n\t\"prefab\" \"0\"\r\n}\r\n",
        "visgroups\r\n{\r\n}\r\n",
        "viewsettings\r\n{\r\n\t\"bSnapToGrid\" \"1\"\r\n\t\"nGridSpacing\" \"16\"\r\n}\r\n",
        "world\r\n{\r\n\t\"id\" \"1\"\r\n\t\"mapversion\" \"1\"\r\n",
        "\t\"classname\" \"worldspawn\"\r\n\t\"skyname\" \"sky_gitvmf_test\"\r\n",
    ));
    let mut next_id = 2;
    let mut side_id = 1;
    for index in 0..SOLIDS {
        let x0 = (index % 150) as i64 * 64 - 4800;
        let y0 = (index / 150 % 150) as i64 * 64 - 4800;
        let z0 = (index / 22_500) as i64 * 64;
        write_box(
            &mut out,
            next_id,
            &mut side_id,
            [x0, y0, z0],
            [x0 + 48, y0 + 48, z0 + 32],
        );
        next_id += 1;
    }
    out.push_str("}\r\n");
    for index in 0..ENTITIES {
        let _ = write!(
            out,
            concat!(
                "entity\r\n{{\r\n\t\"id\" \"{}\"\r\n\t\"classname\" \"light\"\r\n",
                "\t\"targetname\" \"light_{}\"\r\n\t\"_light\" \"255 230 200 300\"\r\n",
                "\t\"origin\" \"{} {} 64\"\r\n\teditor\r\n\t{{\r\n",
                "\t\t\"color\" \"220 30 220\"\r\n\t\t\"visgroupshown\" \"1\"\r\n",
                "\t\t\"visgroupautoshown\" \"1\"\r\n\t\t\"logicalpos\" \"[0 0]\"\r\n\t}}\r\n}}\r\n",
            ),
            next_id,
            index,
            index % 100 * 96,
            index / 100 * 96,
        );
        next_id += 1;
    }
    out.push_str("cameras\r\n{\r\n\t\"activecamera\" \"-1\"\r\n}\r\n");
    out.into_bytes()
}

fn write_box(out: &mut String, id: usize, side_id: &mut usize, min: [i64; 3], max: [i64; 3]) {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    let sides = [
        (
            [x0, y1, z1, x1, y1, z1, x1, y0, z1],
            "[1 0 0 0] 0.25",
            "[0 -1 0 0] 0.25",
        ),
        (
            [x0, y0, z0, x1, y0, z0, x1, y1, z0],
            "[1 0 0 0] 0.25",
            "[0 -1 0 0] 0.25",
        ),
        (
            [x0, y1, z1, x0, y0, z1, x0, y0, z0],
            "[0 1 0 0] 0.25",
            "[0 0 -1 0] 0.25",
        ),
        (
            [x1, y1, z0, x1, y0, z0, x1, y0, z1],
            "[0 1 0 0] 0.25",
            "[0 0 -1 0] 0.25",
        ),
        (
            [x1, y1, z1, x0, y1, z1, x0, y1, z0],
            "[1 0 0 0] 0.25",
            "[0 0 -1 0] 0.25",
        ),
        (
            [x1, y0, z0, x0, y0, z0, x0, y0, z1],
            "[1 0 0 0] 0.25",
            "[0 0 -1 0] 0.25",
        ),
    ];
    let _ = write!(out, "\tsolid\r\n\t{{\r\n\t\t\"id\" \"{id}\"\r\n");
    for ([a, b, c, d, e, f, g, h, i], uaxis, vaxis) in sides {
        let _ = write!(
            out,
            concat!(
                "\t\tside\r\n\t\t{{\r\n\t\t\t\"id\" \"{}\"\r\n",
                "\t\t\t\"plane\" \"({} {} {}) ({} {} {}) ({} {} {})\"\r\n",
                "\t\t\t\"material\" \"GITVMF_TEST/CONCRETE_WALL\"\r\n",
                "\t\t\t\"uaxis\" \"{}\"\r\n\t\t\t\"vaxis\" \"{}\"\r\n",
                "\t\t\t\"rotation\" \"0\"\r\n\t\t\t\"lightmapscale\" \"16\"\r\n",
                "\t\t\t\"smoothing_groups\" \"0\"\r\n\t\t}}\r\n",
            ),
            side_id, a, b, c, d, e, f, g, h, i, uaxis, vaxis,
        );
        *side_id += 1;
    }
    out.push_str(concat!(
        "\t\teditor\r\n\t\t{\r\n\t\t\t\"color\" \"0 180 233\"\r\n",
        "\t\t\t\"visgroupshown\" \"1\"\r\n\t\t\t\"visgroupautoshown\" \"1\"\r\n\t\t}\r\n\t}\r\n",
    ));
}

fn benchmarks(c: &mut Criterion) {
    let bytes = generate_map();
    let document = Document::parse(&bytes).expect("generated map parses");
    assert!(document.to_bytes().expect("generated map writes") == bytes);

    let mut group = c.benchmark_group("large_map");
    group.sample_size(10);
    group.measurement_time(Duration::from_secs(8));
    group.throughput(Throughput::Bytes(bytes.len() as u64));
    group.bench_function("parse", |b| {
        b.iter(|| Document::parse(black_box(&bytes)).unwrap())
    });
    group.bench_function("write", |b| {
        b.iter(|| black_box(&document).to_bytes().unwrap())
    });
    group.bench_function("id_summary", |b| {
        b.iter(|| black_box(&document).id_summary())
    });
    group.bench_function("brush_geometry", |b| {
        b.iter(|| {
            black_box(&document)
                .solids()
                .filter_map(|solid| solid.geometry().ok())
                .count()
        })
    });
    group.finish();
}

criterion_group!(benches, benchmarks);
criterion_main!(benches);
