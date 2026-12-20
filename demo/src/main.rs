//! A real 3D program to compile. `demo/prove.sh` builds it as-is and after `hopla apply`,
//! then opens this window with the measured times as 3D bars.
//! Usage: demo3d [<as-is seconds> <optimized seconds> <first build with empty cache seconds>]
use three_d::*;

fn bar(context: &Context, color: Srgba) -> Gm<Mesh, PhysicalMaterial> {
    Gm::new(
        Mesh::new(context, &CpuMesh::cube()),
        PhysicalMaterial::new_opaque(
            context,
            &CpuMaterial {
                albedo: color,
                ..Default::default()
            },
        ),
    )
}

fn main() {
    let t: Vec<f32> = std::env::args().skip(1).filter_map(|a| a.parse().ok()).collect();
    let (title, times) = match t[..] {
        [before, after, first] if before > 0.0 && after > 0.0 => (
            format!(
                "Clean build: {before:.1} s as-is, {after:.1} s optimized ({:+.0} %) | first build with empty cache: {first:.1} s",
                (after / before - 1.0) * 100.0
            ),
            [before, after, first],
        ),
        _ => (
            "demo3d: run demo/prove.sh to measure the build".to_string(),
            [1.0, 1.0, 1.0],
        ),
    };
    let window = Window::new(WindowSettings {
        title,
        max_size: Some((1280, 720)),
        ..Default::default()
    })
    .unwrap();
    let context = window.gl();

    let mut camera = Camera::new_perspective(
        window.viewport(),
        vec3(6.0, 4.5, 7.0),
        vec3(0.0, 1.2, 0.0),
        vec3(0.0, 1.0, 0.0),
        degrees(45.0),
        0.1,
        1000.0,
    );
    let mut control = OrbitControl::new(camera.target(), 2.0, 50.0);

    // Bars: as-is (red), optimized (green), first build with an empty cache (amber).
    let colors = [
        Srgba::new(220, 70, 60, 255),
        Srgba::new(40, 170, 90, 255),
        Srgba::new(230, 170, 40, 255),
    ];
    let mut bars: Vec<_> = colors.iter().map(|&c| bar(&context, c)).collect();
    let max = times.iter().cloned().fold(f32::MIN, f32::max);

    let mut ground = bar(&context, Srgba::new(200, 200, 205, 255));
    ground.set_transformation(
        Mat4::from_translation(vec3(0.0, -0.05, 0.0)) * Mat4::from_nonuniform_scale(4.0, 0.05, 2.0),
    );

    // Small spheres orbiting the bars: something to look at while it renders.
    let mut moons: Vec<_> = (0..12)
        .map(|i| {
            Gm::new(
                Mesh::new(&context, &CpuMesh::sphere(16)),
                PhysicalMaterial::new_opaque(
                    &context,
                    &CpuMaterial {
                        albedo: Srgba::new(60, 110 + (i * 10) as u8, 220, 255),
                        ..Default::default()
                    },
                ),
            )
        })
        .collect();

    let light0 = DirectionalLight::new(&context, 1.0, Srgba::WHITE, vec3(-0.5, -1.0, -0.6));
    let light1 = DirectionalLight::new(&context, 0.4, Srgba::WHITE, vec3(0.6, -0.3, 0.5));

    window.render_loop(move |mut frame_input| {
        camera.set_viewport(frame_input.viewport);
        control.handle_events(&mut camera, &mut frame_input.events);

        let s = (frame_input.accumulated_time / 1000.0) as f32;
        let grow = (s / 1.5).min(1.0); // bars rise over 1.5 s
        for (i, b) in bars.iter_mut().enumerate() {
            let h = 3.0 * times[i] / max * grow + 0.01;
            b.set_transformation(
                Mat4::from_translation(vec3(-2.0 + 2.0 * i as f32, h / 2.0, 0.0))
                    * Mat4::from_nonuniform_scale(0.6, h / 2.0, 0.6),
            );
        }
        for (i, m) in moons.iter_mut().enumerate() {
            let a = s * 0.6 + i as f32 * std::f32::consts::TAU / 12.0;
            m.set_transformation(
                Mat4::from_translation(vec3(3.6 * a.cos(), 0.4 + 0.3 * (a * 2.0).sin(), 2.2 * a.sin()))
                    * Mat4::from_scale(0.12),
            );
        }

        frame_input
            .screen()
            .clear(ClearState::color_and_depth(0.95, 0.95, 0.97, 1.0, 1.0))
            .render(
                &camera,
                ground
                    .into_iter()
                    .chain(bars.iter().flat_map(|b| b.into_iter()))
                    .chain(moons.iter().flat_map(|m| m.into_iter())),
                &[&light0, &light1],
            );
        FrameOutput::default()
    });
}
