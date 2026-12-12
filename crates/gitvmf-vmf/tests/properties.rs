//! Property tests: lossless round-trips and brush geometry invariants.

use gitvmf_vmf::{Block, Document, KeyValue, ON_EPSILON, Plane, Vec3, brush_from_planes};
use proptest::prelude::*;

/// A string token as it appears in the text.
#[derive(Debug, Clone)]
struct Token {
    text: String,
    quoted: bool,
}

#[derive(Debug, Clone)]
enum Node {
    Pair(Token, Token),
    Block(Token, Vec<Node>),
}

fn token() -> impl Strategy<Value = Token> {
    prop_oneof![
        "[A-Za-z0-9_.$-]{1,8}".prop_map(|text| Token {
            text,
            quoted: false
        }),
        "[^\"]{0,12}".prop_map(|text| Token { text, quoted: true }),
    ]
}

fn nodes() -> impl Strategy<Value = Vec<Node>> {
    let leaf = (token(), token()).prop_map(|(key, value)| Node::Pair(key, value));
    let node = leaf.prop_recursive(4, 48, 6, |inner| {
        prop_oneof![
            (token(), token()).prop_map(|(key, value)| Node::Pair(key, value)),
            (token(), prop::collection::vec(inner, 0..6))
                .prop_map(|(name, children)| Node::Block(name, children)),
        ]
    });
    prop::collection::vec(node, 0..6)
}

fn trivia() -> impl Strategy<Value = String> {
    let piece = prop_oneof![
        Just(" "),
        Just("\t"),
        Just("\n"),
        Just("\r\n"),
        Just("// note\n"),
        Just("//\r\n"),
    ];
    prop::collection::vec(piece, 0..4).prop_map(|pieces| pieces.concat())
}

/// Renders nodes as KeyValues text, taking trivia from a pool in turn.
struct Renderer<'a> {
    out: String,
    pool: &'a [String],
    next: usize,
    last_unquoted: bool,
}

impl Renderer<'_> {
    fn trivia(&mut self, next_unquoted: bool) {
        let trivia = self.pool[self.next % self.pool.len()].clone();
        self.next += 1;
        self.push_trivia(&trivia, next_unquoted);
    }

    fn push_trivia(&mut self, trivia: &str, next_unquoted: bool) {
        // Keep neighbouring unquoted strings, or an unquoted string and a
        // comment, from reading as one token.
        if self.last_unquoted && ((trivia.is_empty() && next_unquoted) || trivia.starts_with('/')) {
            self.out.push(' ');
        }
        self.out.push_str(trivia);
        if !trivia.is_empty() {
            self.last_unquoted = false;
        }
    }

    fn token(&mut self, token: &Token) {
        self.trivia(!token.quoted);
        if token.quoted {
            self.out.push('"');
            self.out.push_str(&token.text);
            self.out.push('"');
        } else {
            self.out.push_str(&token.text);
        }
        self.last_unquoted = !token.quoted;
    }

    fn brace(&mut self, brace: char) {
        self.trivia(false);
        self.out.push(brace);
        self.last_unquoted = false;
    }

    fn nodes(&mut self, nodes: &[Node]) {
        for node in nodes {
            match node {
                Node::Pair(key, value) => {
                    self.token(key);
                    self.token(value);
                }
                Node::Block(name, children) => {
                    self.token(name);
                    self.brace('{');
                    self.nodes(children);
                    self.brace('}');
                }
            }
        }
    }
}

fn render(nodes: &[Node], pool: &[String], ending: &str) -> String {
    let mut renderer = Renderer {
        out: String::new(),
        pool,
        next: 0,
        last_unquoted: false,
    };
    renderer.nodes(nodes);
    let last = renderer.pool[renderer.next % renderer.pool.len()].clone();
    renderer.push_trivia(&format!("{last}{ending}"), false);
    renderer.out
}

/// Builds the expected tree with the public API.
fn build(nodes: &[Node]) -> Vec<gitvmf_vmf::Item> {
    nodes
        .iter()
        .map(|node| match node {
            Node::Pair(key, value) => KeyValue::new(&key.text, &value.text).into(),
            Node::Block(name, children) => {
                let mut block = Block::new(&name.text);
                block.items = build(children);
                block.into()
            }
        })
        .collect()
}

fn document(nodes: &[Node]) -> Document {
    let mut document = Document::new();
    document.items = build(nodes);
    document
}

proptest! {
    #[test]
    fn formatted_text_round_trips_exactly(
        nodes in nodes(),
        pool in prop::collection::vec(trivia(), 1..16),
        ending in prop_oneof![Just(""), Just("// end")],
    ) {
        let text = render(&nodes, &pool, ending);
        let parsed = Document::parse(text.as_bytes())
            .map_err(|error| TestCaseError::fail(format!("{error} in {text:?}")))?;
        prop_assert!(parsed.content_eq(&document(&nodes)));
        prop_assert_eq!(parsed.to_bytes().unwrap(), text.as_bytes());
    }

    #[test]
    fn generated_documents_survive_writing_and_reading(
        nodes in nodes(),
        lf in any::<bool>(),
    ) {
        let mut original = document(&nodes);
        if lf {
            original.set_newline(gitvmf_vmf::Newline::Lf);
        }
        let text = original.to_text().unwrap();
        let parsed = Document::parse_str(&text).unwrap();
        prop_assert!(parsed.content_eq(&original));
        prop_assert_eq!(parsed.to_text().unwrap(), text);
    }

    #[test]
    fn any_parsable_bytes_round_trip(
        bytes in prop::collection::vec(
            prop_oneof![
                Just(b'"'), Just(b'{'), Just(b'}'), Just(b' '), Just(b'\n'),
                Just(b'\r'), Just(b'/'), Just(b'a'), Just(0xEF), Just(0xBB),
                Just(0xBF), Just(0x97), any::<u8>(),
            ],
            0..200,
        ),
    ) {
        if let Ok(document) = Document::parse(&bytes) {
            prop_assert_eq!(document.to_bytes().unwrap(), bytes);
        }
    }
}

fn box_planes(min: Vec3, max: Vec3) -> Vec<Plane> {
    let (x0, y0, z0, x1, y1, z1) = (min.x, min.y, min.z, max.x, max.y, max.z);
    let v = Vec3::new;
    [
        [v(x0, y1, z1), v(x1, y1, z1), v(x1, y0, z1)],
        [v(x0, y0, z0), v(x1, y0, z0), v(x1, y1, z0)],
        [v(x0, y1, z1), v(x0, y0, z1), v(x0, y0, z0)],
        [v(x1, y1, z0), v(x1, y0, z0), v(x1, y0, z1)],
        [v(x1, y1, z1), v(x0, y1, z1), v(x0, y1, z0)],
        [v(x1, y0, z0), v(x0, y0, z0), v(x0, y0, z1)],
    ]
    .into_iter()
    .map(|points| Plane::from_points(points).unwrap())
    .collect()
}

fn vec3(range: std::ops::RangeInclusive<i32>) -> impl Strategy<Value = Vec3> {
    (range.clone(), range.clone(), range)
        .prop_map(|(x, y, z)| Vec3::new(f64::from(x), f64::from(y), f64::from(z)))
}

/// A box with up to three extra planes that cut it but keep its center
/// strictly inside.
fn convex_brush() -> impl Strategy<Value = (Vec3, Vec3, Vec<Plane>)> {
    let cut = (vec3(-8..=8), 1..=64i32);
    (
        vec3(-2048..=2048),
        vec3(1..=512),
        prop::collection::vec(cut, 0..3),
    )
        .prop_filter_map("cut normal is zero", |(min, size, cuts)| {
            let max = min + size;
            let center = (min + max) * 0.5;
            let mut planes = box_planes(min, max);
            for (direction, margin) in cuts {
                let normal = direction.normalized()?;
                planes.push(Plane {
                    normal,
                    dist: normal.dot(center) + f64::from(margin).min(size.max_abs()),
                });
            }
            Some((min, max, planes))
        })
}

proptest! {
    #[test]
    fn boxes_have_their_exact_bounds(min in vec3(-4096..=4096), size in vec3(1..=1024)) {
        let max = min + size;
        let geometry = brush_from_planes(&box_planes(min, max)).unwrap();
        prop_assert_eq!(geometry.vertices.len(), 8);
        prop_assert_eq!(geometry.aabb.min, min);
        prop_assert_eq!(geometry.aabb.max, max);
    }

    #[test]
    fn vertices_lie_inside_every_plane((min, max, planes) in convex_brush()) {
        let geometry = brush_from_planes(&planes).unwrap();
        for vertex in &geometry.vertices {
            for plane in &planes {
                prop_assert!(plane.distance_to(*vertex) <= 2.0 * ON_EPSILON);
            }
        }
        prop_assert!(geometry.aabb.min.x >= min.x - ON_EPSILON);
        prop_assert!(geometry.aabb.max.z <= max.z + ON_EPSILON);
        for (face, plane) in geometry.faces.iter().zip(&planes) {
            if face.len() >= 3 {
                let normal = (face[1] - face[0]).cross(face[2] - face[0]);
                prop_assert!(normal.dot(plane.normal) >= 0.0);
            }
        }
    }

    #[test]
    fn translating_planes_translates_the_brush(
        (_, _, planes) in convex_brush(),
        offset in vec3(-1024..=1024),
    ) {
        let moved: Vec<Plane> = planes
            .iter()
            .map(|plane| Plane {
                normal: plane.normal,
                dist: plane.dist + plane.normal.dot(offset),
            })
            .collect();
        let before = brush_from_planes(&planes).unwrap();
        let after = brush_from_planes(&moved).unwrap();
        let expected = before.aabb.translated(offset);
        prop_assert!(after.aabb.min.distance(expected.min) < 4.0 * ON_EPSILON);
        prop_assert!(after.aabb.max.distance(expected.max) < 4.0 * ON_EPSILON);
    }
}
