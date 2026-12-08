// Scratch (never commit): a movie's display tree from a class (or the root), names, depths, sizes.
use aerugo_sim::flash::{Movie, Node};
fn show(m: &Movie, n: &Node, depth: usize, max: usize) {
    let name =
        m.swf.classes.iter().find(|&(_, &id)| Some(id) == n.character).map(|(k, _)| k.as_str()).unwrap_or("");
    println!(
        "{}{} d{} ch{:?} [{}] at ({:.1},{:.1}) {:.1}x{:.1} vis{} clip{} frames{}",
        "  ".repeat(depth),
        n.name,
        n.depth,
        n.character,
        name,
        n.x(),
        n.y(),
        n.width(m),
        n.height(m),
        n.visible,
        n.clip_depth,
        n.character.and_then(|c| m.swf.sprite(c)).map_or(0, |t| t.frames.len())
    );
    if depth < max {
        for c in &n.children {
            show(m, c, depth + 1, max);
        }
    }
}
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let path = std::env::var("SWF").unwrap_or("ffx_data/gamedata/ps3data/flash/saveload_jp.swf".into());
    let path = path.as_str();
    let swf = aerugo_formats::swf::Swf::parse(&vfs.read(path).unwrap()).unwrap();
    let m = Movie::new(path, swf);
    let class = std::env::args().nth(1).unwrap_or_default();
    let max: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(3);
    let n = if class.is_empty() {
        let mut root = Node::empty("root");
        for f in &m.swf.root.frames {
            for op in f {
                if let aerugo_formats::swf::DisplayOp::Place(p) = op {
                    if let Some(id) = p.character {
                        let mut c = Node::new(&m, id);
                        c.depth = i32::from(p.depth);
                        if let Some(mm) = p.matrix {
                            c.matrix = mm;
                        }
                        c.name = p.name.clone().unwrap_or_default();
                        root.children.push(c);
                    }
                }
            }
        }
        root
    } else if let Ok(id) = class.parse::<u16>() {
        Node::new(&m, id)
    } else {
        Node::of_class(&m, &class).unwrap()
    };
    show(&m, &n, 0, max);
    println!("grids {:?}", m.swf.scaling_grids);
    let labels: Vec<_> =
        n.character.and_then(|c| m.swf.sprite(c)).map(|t| t.labels.clone()).unwrap_or_default();
    println!("labels {labels:?}");
}
