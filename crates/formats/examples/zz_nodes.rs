//! Scratch (never commit): every PNode's and the first PWorldMatrix's fields of a cluster.
use aerugo_formats::phyre::Cluster;
fn main() {
    let inst = aerugo_vfs::install_from_env().unwrap();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&inst).unwrap();
    let path = std::env::args().nth(1).unwrap();
    let c = Cluster::parse(vfs.read(&path).unwrap()).unwrap();
    let nodes = c.objects("PNode");
    println!("{} nodes", nodes.len());
    for (k, n) in nodes.iter().enumerate().take(12) {
        println!(
            "node {k} local {:?} parent {:?}",
            c.floats(*n, "m_localMatrix.m_elements", 16),
            c.target(*n, "m_parent").map(|p| nodes.iter().position(|&x| x == p))
        );
    }
    for w in c.objects("PWorldMatrix").iter().take(3) {
        println!("world {:?}", c.floats(*w, "m_matrix.m_elements", 16));
    }
    for n in nodes.iter().take(0) {
        for f in c.describe(*n) {
            println!(
                "  node {}: {} = {}",
                f.type_name,
                f.name,
                f.value.chars().take(160).collect::<String>()
            );
        }
    }
    for w in c.objects("PWorldMatrix").iter().take(1) {
        for f in c.describe(*w) {
            println!(
                "  worldmatrix {}: {} = {}",
                f.type_name,
                f.name,
                f.value.chars().take(200).collect::<String>()
            );
        }
    }
    let mut classes: Vec<String> = Vec::new();
    for (i, _) in c.data().iter().enumerate().take(0) {
        let _ = i;
    }
    for name in ["PSceneRoot", "PScene", "PLevel", "PCamera", "PLight"] {
        let o = c.objects(name);
        if !o.is_empty() {
            classes.push(format!("{name}:{}", o.len()));
        }
    }
    println!("{classes:?}");
}
