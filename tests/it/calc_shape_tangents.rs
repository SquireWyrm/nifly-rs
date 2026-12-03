//! Tests for NifFile::calc_shape_tangents.

use crate::common::{
    load, overfill_starfield_mesh, reload, shape, shape_index, starfield_with_mesh, upstream,
};

use nifly::{
    file::NifFile,
    geometry::{BsGeometry, NiShape},
    object3d::Vec3,
};

/// (tangents, bitangents) of the shape named `name`.
fn frame(nif: &NifFile, name: &str) -> (Vec<Vec3>, Vec<Vec3>) {
    let s = shape(nif, name);
    (
        nif.view_of(s).unwrap().tangents().unwrap(),
        nif.view_of(s).unwrap().bitangents().unwrap(),
    )
}

/// Tangents calculated on a fresh copy of the file.
fn calculated(file: fn() -> NifFile, name: &str) -> (Vec<Vec3>, Vec<Vec3>) {
    let mut nif = file();
    assert!(
        nif.edit::<nifly::geometry::NiShape>(shape_index(&nif, name))
            .is_some_and(|mut e| e.calc_tangents())
    );
    frame(&nif, name)
}

/// Checks that tangents are unit length and perpendicular to the normals, and returns how many
/// bitangents aren't unit length and perpendicular to both, all within `tol`.
fn check_frame(nif: &NifFile, name: &str, tol: f32) -> usize {
    let normals = nif.view_of(shape(nif, name)).unwrap().normals().unwrap();
    let (tangents, bitangents) = frame(nif, name);
    let mut skewed = 0;
    for ((n, t), b) in normals.iter().zip(&tangents).zip(&bitangents) {
        assert!(
            (t.length() - 1.0).abs() < tol && t.dot(*n).abs() < tol,
            "{n:?} {t:?}"
        );
        if (b.length() - 1.0).abs() >= tol || b.dot(*n).abs() >= tol || b.dot(*t).abs() >= tol {
            skewed += 1;
        }
    }
    skewed
}

fn cuirass() -> NifFile {
    upstream("TestNifFile_Skinned_OB")
}

fn cube() -> NifFile {
    load("Cube")
}

#[test]
fn recalculates() {
    // NiTriShapeData: overwrite them, then calculate them back.
    let mut nif = cuirass();
    let shape = shape_index(&nif, "Cuirass");
    let expected = calculated(cuirass, "Cuirass");
    assert!(
        nif.edit::<nifly::geometry::NiShape>(shape)
            .is_some_and(|mut e| e.set_tangents(&vec![Vec3::X; 1354]))
    );
    assert!(
        nif.edit::<nifly::geometry::NiShape>(shape)
            .is_some_and(|mut e| e.set_bitangents(&vec![Vec3::X; 1354]))
    );
    assert!(
        nif.edit::<nifly::geometry::NiShape>(shape)
            .is_some_and(|mut e| e.calc_tangents())
    );
    assert_eq!(frame(&nif, "Cuirass"), expected);
    // Where the u direction is nearly parallel to the normal, the bitangent can end up skewed or
    // zero.
    let skewed = check_frame(&nif, "Cuirass", 1e-3);
    assert!(skewed * 50 < 1354, "{skewed}");
    assert_eq!(frame(&reload(&mut nif), "Cuirass"), expected);

    // BSTriShape, stored at reduced precision.
    let mut nif = cube();
    let shape = shape_index(&nif, "Cube");
    let expected = calculated(cube, "Cube");
    assert!(
        nif.edit::<nifly::geometry::NiShape>(shape)
            .is_some_and(|mut e| e.set_tangents(&[Vec3::X; 14]))
    );
    assert!(
        nif.edit::<nifly::geometry::NiShape>(shape)
            .is_some_and(|mut e| e.calc_tangents())
    );
    assert_eq!(frame(&nif, "Cube"), expected);
    assert_eq!(check_frame(&nif, "Cube", 0.05), 0);
}

#[test]
fn adds_them_along_the_uvs() {
    // A flat Morrowind quad with normals and UVs but no tangents.
    let mut nif = upstream("TestNifFile_Billboard_MW");
    let name = "Tri BM_Snow_01";
    let s = shape(&nif, name);
    assert!(nif.view_of(s).unwrap().tangents().is_none());
    let (v, uv) = (
        nif.view_of(s).unwrap().vertices().unwrap(),
        nif.view_of(s).unwrap().uvs().unwrap(),
    );
    let [a, b, c] = nif.view_of(s).unwrap().triangles().unwrap()[0].map(usize::from);

    assert!(
        nif.edit::<nifly::geometry::NiShape>(shape_index(&nif, name))
            .is_some_and(|mut e| e.calc_tangents())
    );
    assert_eq!(check_frame(&nif, name, 1e-4), 0);

    // Solve the first triangle for the directions of increasing u and v.
    let (e1, e2) = (v[b] - v[a], v[c] - v[a]);
    let (s1, s2, t1, t2) = (
        uv[b][0] - uv[a][0],
        uv[c][0] - uv[a][0],
        uv[b][1] - uv[a][1],
        uv[c][1] - uv[a][1],
    );
    let det = s1 * t2 - s2 * t1;
    let along_u = ((e1 * t2 - e2 * t1) / det).normalize();
    let along_v = ((e2 * s1 - e1 * s2) / det).normalize();
    let (tangents, bitangents) = frame(&nif, name);
    for (t, b) in tangents.iter().zip(&bitangents) {
        assert!(t.dot(along_v) > 0.999, "{t:?} vs {along_v:?}");
        assert!(b.dot(along_u) > 0.999, "{b:?} vs {along_u:?}");
    }
}

#[test]
fn false_without_normals_and_uvs() {
    // Morrowind's editor marker has normals but no UVs.
    let mut nif = upstream("TestNifFile_Static_MW");
    let name = "Tri EditorMarker_box_02";
    assert!(nif.view_of(shape(&nif, name)).unwrap().uvs().is_none());
    assert!(
        !nif.edit::<nifly::geometry::NiShape>(shape_index(&nif, name))
            .is_some_and(|mut e| e.calc_tangents())
    );
    assert!(nif.view_of(shape(&nif, name)).unwrap().tangents().is_none());

    let mut nif = upstream("TestNifFile_Particles_MW");
    assert!(
        !nif.edit::<nifly::geometry::NiShape>(shape_index(&nif, "Blizzard"))
            .is_some_and(|mut e| e.calc_tangents())
    );

    // Starfield meshes past 65535 vertices are left alone.
    let (mut nif, shape) = starfield_with_mesh();
    overfill_starfield_mesh(&mut nif, shape);
    let before = nif
        .block_of::<BsGeometry>(shape)
        .unwrap()
        .mesh(0)
        .unwrap()
        .tangents();
    assert!(
        !nif.edit::<nifly::geometry::NiShape>(shape)
            .is_some_and(|mut e| e.calc_tangents())
    );
    assert_eq!(
        nif.block_of::<BsGeometry>(shape)
            .unwrap()
            .mesh(0)
            .unwrap()
            .tangents(),
        before
    );

    let mut nif = cube();
    let count = nif.blocks().count();
    for i in [0, count, usize::MAX] {
        assert!(
            !nif.edit::<nifly::geometry::NiShape>(i)
                .is_some_and(|mut e| e.calc_tangents()),
            "{i}"
        );
    }
}

#[test]
fn starfield_mesh() {
    let (mut nif, shape) = starfield_with_mesh();
    assert!(nif.edit::<NiShape>(shape).unwrap().calc_tangents());
    let mesh = nif.block_of::<BsGeometry>(shape).unwrap().mesh(0).unwrap();
    let (normals, tangents, ws) = (mesh.normals(), mesh.tangents(), mesh.tangent_ws());
    assert_eq!(tangents.len(), normals.len());
    assert!(ws.iter().all(|&w| w == 0 || w == 3));
    for (n, t) in normals.iter().zip(&tangents) {
        assert!(
            (t.length() - 1.0).abs() < 1e-3 && t.dot(*n).abs() < 1e-2,
            "{n:?} {t:?}"
        );
    }
}

#[test]
fn starfield_follows_u() {
    let mut nif = NifFile::create(nifly::file::NifVersion::STARFIELD);
    let vertices = [
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        Vec3::new(1.0, 1.0, 0.0),
    ];
    let uvs = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    let shape = nif
        .create_shape("Quad", &vertices, &[[0, 1, 2], [2, 1, 3]], Some(&uvs), None)
        .unwrap();
    let mesh = nif
        .block_of_mut::<BsGeometry>(shape)
        .unwrap()
        .mesh_mut(0)
        .unwrap();
    assert!(mesh.set_tangent_ws(&[1; 4]));
    assert!(nif.edit::<NiShape>(shape).unwrap().calc_tangents());

    let mesh = nif.block_of::<BsGeometry>(shape).unwrap().mesh(0).unwrap();
    for t in mesh.tangents() {
        assert!(t.distance(Vec3::X) < 1e-5, "{t:?}");
    }
    // The bitangent, normal × tangent, is +Y, the v direction.
    assert_eq!(mesh.tangent_ws(), [3; 4]);
}
