use std::sync::{Arc, Mutex};

use eframe::glow::{self, HasContext};
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Shape, Stroke, Ui, Vec2};
use glam::{Mat4, Vec3, Vec4};

use crate::theme;

#[derive(Debug, Clone)]
pub struct ViewportTriangle {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub c: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
}

#[derive(Debug, Clone)]
pub struct ViewportLine {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub color: [f32; 3],
}

#[derive(Debug, Clone)]
pub struct ViewportMarker {
    pub position: [f32; 3],
    pub label: String,
    pub color: Color32,
    pub radius: f32,
    pub show_label: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ViewportSceneData {
    pub triangles: Vec<ViewportTriangle>,
    pub lines: Vec<ViewportLine>,
    pub markers: Vec<ViewportMarker>,
    pub center: [f32; 3],
    pub radius: f32,
    pub grid_y: f32,
}

#[derive(Debug, Clone)]
pub struct ViewportCameraState {
    pub yaw: f32,
    pub pitch: f32,
    pub distance_factor: f32,
    pub pan: [f32; 2],
    pub ortho_25d: bool,
    pub solid: bool,
    pub wireframe: bool,
    pub show_grid: bool,
    pub show_axes: bool,
    pub show_markers: bool,
}

impl Default for ViewportCameraState {
    fn default() -> Self {
        Self {
            yaw: 0.65,
            pitch: 0.42,
            distance_factor: 2.6,
            pan: [0.0, 0.0],
            ortho_25d: false,
            solid: true,
            wireframe: true,
            show_grid: true,
            show_axes: true,
            show_markers: true,
        }
    }
}

impl ViewportCameraState {
    pub fn reset(&mut self) {
        self.yaw = 0.65;
        self.pitch = 0.42;
        self.distance_factor = 2.6;
        self.pan = [0.0, 0.0];
    }

    pub fn build_view_proj(&self, center: Vec3, radius: f32, aspect: f32) -> (Mat4, Vec3) {
        let r = radius.max(0.5);
        let dist = r * self.distance_factor.max(0.4);
        let aspect = aspect.max(0.1);

        if self.ortho_25d {
            // 2.5D Orthographic / Side-View lock parallel to XY plane looking along -Z
            let half_h = (dist * 0.42).max(0.5);
            let half_w = half_h * aspect;
            let pan_world_x = -self.pan[0] * (half_h * 2.0 / 500.0);
            let pan_world_y = self.pan[1] * (half_h * 2.0 / 500.0);
            let target = center + Vec3::new(pan_world_x, pan_world_y, 0.0);
            let cam_pos = target + Vec3::new(0.0, 0.0, dist * 2.0 + r * 4.0);
            let view = Mat4::look_at_rh(cam_pos, target, Vec3::Y);
            let proj = Mat4::orthographic_rh_gl(
                -half_w,
                half_w,
                -half_h,
                half_h,
                0.05,
                (dist * 6.0 + r * 12.0).max(200.0),
            );
            (proj * view, cam_pos)
        } else {
            let cy = self.yaw.cos();
            let sy = self.yaw.sin();
            let cp = self.pitch.cos();
            let sp = self.pitch.sin();
            let dir = Vec3::new(cp * sy, sp, cp * cy);
            let forward = (-dir).normalize_or_zero();
            let right = forward.cross(Vec3::Y).normalize_or_zero();
            let up = right.cross(forward).normalize_or_zero();

            let pan_scale = dist * 0.0022;
            let target = center - right * (self.pan[0] * pan_scale) + up * (self.pan[1] * pan_scale);
            let cam_pos = target + dir * dist;
            let view = Mat4::look_at_rh(cam_pos, target, Vec3::Y);
            let near = (dist * 0.01).clamp(0.05, 1.0);
            let far = (dist * 12.0 + r * 10.0).max(500.0);
            let proj = Mat4::perspective_rh_gl(48.0_f32.to_radians(), aspect, near, far);
            (proj * view, cam_pos)
        }
    }
}

struct GlowPipeline {
    program: glow::Program,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    u_mvp: Option<glow::UniformLocation>,
    u_unlit: Option<glow::UniformLocation>,
}

// Safety: GlowPipeline is only ever accessed on the OpenGL main thread inside egui_glow::CallbackFn.
unsafe impl Send for GlowPipeline {}
unsafe impl Sync for GlowPipeline {}

impl GlowPipeline {
    fn create(gl: &glow::Context) -> Result<Self, String> {
        const VS_SRC: &str = r#"#version 330 core
layout (location = 0) in vec3 a_pos;
layout (location = 1) in vec3 a_normal;
layout (location = 2) in vec3 a_color;

uniform mat4 u_mvp;

out vec3 v_normal;
out vec3 v_color;

void main() {
    v_normal = a_normal;
    v_color = a_color;
    gl_Position = u_mvp * vec4(a_pos, 1.0);
}
"#;

        const FS_SRC: &str = r#"#version 330 core
in vec3 v_normal;
in vec3 v_color;

uniform int u_unlit;

out vec4 frag_color;

void main() {
    if (u_unlit != 0) {
        frag_color = vec4(v_color, 1.0);
        return;
    }
    vec3 n = normalize(v_normal);
    vec3 key_dir = normalize(vec3(0.45, 0.85, 0.55));
    vec3 fill_dir = normalize(vec3(-0.6, 0.3, -0.5));
    float key_l = abs(dot(n, key_dir));
    float fill_l = max(dot(n, fill_dir), 0.0) * 0.25;
    float shade = clamp(0.28 + 0.68 * key_l + fill_l, 0.0, 1.0);
    frag_color = vec4(v_color * shade, 1.0);
}
"#;

        unsafe {
            let program = gl
                .create_program()
                .map_err(|e| format!("create_program: {e}"))?;
            let vs = compile_shader(gl, glow::VERTEX_SHADER, VS_SRC)?;
            let fs = compile_shader(gl, glow::FRAGMENT_SHADER, FS_SRC)?;
            gl.attach_shader(program, vs);
            gl.attach_shader(program, fs);
            gl.link_program(program);
            let linked = gl.get_program_link_status(program);
            let log = gl.get_program_info_log(program);
            gl.detach_shader(program, vs);
            gl.detach_shader(program, fs);
            gl.delete_shader(vs);
            gl.delete_shader(fs);
            if !linked {
                gl.delete_program(program);
                return Err(format!("link_program failed: {log}"));
            }

            let vao = gl
                .create_vertex_array()
                .map_err(|e| format!("create_vertex_array: {e}"))?;
            let vbo = gl
                .create_buffer()
                .map_err(|e| format!("create_buffer: {e}"))?;

            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let stride = (9 * std::mem::size_of::<f32>()) as i32;
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(
                1,
                3,
                glow::FLOAT,
                false,
                stride,
                (3 * std::mem::size_of::<f32>()) as i32,
            );
            gl.enable_vertex_attrib_array(2);
            gl.vertex_attrib_pointer_f32(
                2,
                3,
                glow::FLOAT,
                false,
                stride,
                (6 * std::mem::size_of::<f32>()) as i32,
            );
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            gl.bind_vertex_array(None);

            let u_mvp = gl.get_uniform_location(program, "u_mvp");
            let u_unlit = gl.get_uniform_location(program, "u_unlit");

            Ok(Self {
                program,
                vao,
                vbo,
                u_mvp,
                u_unlit,
            })
        }
    }

    fn draw_buffer(
        &self,
        gl: &glow::Context,
        mvp: &Mat4,
        verts: &[f32],
        mode: u32,
        unlit: bool,
    ) {
        if verts.is_empty() {
            return;
        }
        unsafe {
            gl.use_program(Some(self.program));
            gl.uniform_matrix_4_f32_slice(self.u_mvp.as_ref(), false, &mvp.to_cols_array());
            gl.uniform_1_i32(self.u_unlit.as_ref(), if unlit { 1 } else { 0 });

            gl.bind_vertex_array(Some(self.vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            let byte_slice = std::slice::from_raw_parts(
                verts.as_ptr() as *const u8,
                std::mem::size_of_val(verts),
            );
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, byte_slice, glow::STREAM_DRAW);
            let vertex_count = (verts.len() / 9) as i32;
            gl.draw_arrays(mode, 0, vertex_count);
        }
    }
}

unsafe fn compile_shader(
    gl: &glow::Context,
    shader_type: u32,
    src: &str,
) -> Result<glow::Shader, String> {
    let shader = gl
        .create_shader(shader_type)
        .map_err(|e| format!("create_shader: {e}"))?;
    gl.shader_source(shader, src);
    gl.compile_shader(shader);
    if !gl.get_shader_compile_status(shader) {
        let log = gl.get_shader_info_log(shader);
        gl.delete_shader(shader);
        return Err(format!("shader compile failed: {log}"));
    }
    Ok(shader)
}

/// Reusable hardware-accelerated `egui_glow` 3D viewport with automatic software fallback.
pub struct Viewport3D {
    pipeline: Arc<Mutex<Option<GlowPipeline>>>,
    gl_failed: Arc<Mutex<bool>>,
    pub use_gl: bool,
}

impl Default for Viewport3D {
    fn default() -> Self {
        Self::new(true)
    }
}

impl Viewport3D {
    pub fn new(use_gl: bool) -> Self {
        Self {
            pipeline: Arc::new(Mutex::new(None)),
            gl_failed: Arc::new(Mutex::new(false)),
            use_gl,
        }
    }

    pub fn show(
        &self,
        ui: &mut Ui,
        scene: &ViewportSceneData,
        cam: &mut ViewportCameraState,
    ) -> Rect {
        let avail = ui.available_size();
        let size = Vec2::new(avail.x.max(200.0), avail.y.max(220.0));
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());

        // Interactive orbit / pan / zoom controls
        if resp.dragged_by(egui::PointerButton::Primary) {
            let delta = resp.drag_delta();
            if cam.ortho_25d {
                cam.pan[0] += delta.x;
                cam.pan[1] += delta.y;
            } else {
                cam.yaw += delta.x * 0.01;
                cam.pitch = (cam.pitch + delta.y * 0.01).clamp(-1.45, 1.45);
            }
        } else if resp.dragged_by(egui::PointerButton::Secondary)
            || resp.dragged_by(egui::PointerButton::Middle)
        {
            let delta = resp.drag_delta();
            cam.pan[0] += delta.x;
            cam.pan[1] += delta.y;
        }
        if resp.hovered() {
            let scroll = ui.input(|i| i.raw_scroll_delta.y);
            if scroll.abs() > 0.0 {
                let factor = (1.0 - scroll * 0.002).clamp(0.7, 1.3);
                cam.distance_factor = (cam.distance_factor * factor).clamp(0.5, 14.0);
            }
        }

        let painter = ui.painter_at(rect);
        painter.rect(
            rect,
            Rounding::same(4.0),
            theme::BG_BASE,
            Stroke::new(1.0_f32, theme::BORDER),
        );

        let center = Vec3::from_array(scene.center);
        let radius = scene.radius.max(0.5);
        let aspect = (rect.width() / rect.height().max(1.0)).max(0.1);
        let (mvp, _cam_pos) = cam.build_view_proj(center, radius, aspect);

        // Assemble helper lines (grid + axes + scene custom lines + wireframe edges)
        let mut all_lines: Vec<ViewportLine> = Vec::with_capacity(scene.lines.len() + 64);
        if cam.show_grid {
            append_grid_lines(&mut all_lines, center, radius, scene.grid_y);
        }
        if cam.show_axes {
            append_axis_lines(&mut all_lines, radius * 1.1);
        }
        all_lines.extend(scene.lines.iter().cloned());

        let gl_ok = self.use_gl && !*self.gl_failed.lock().unwrap();
        if gl_ok {
            let tri_buf = if cam.solid {
                pack_triangles(&scene.triangles)
            } else {
                Vec::new()
            };
            let mut line_buf = pack_lines(&all_lines);
            if cam.wireframe {
                let wire_col = if cam.solid {
                    [0.39, 0.40, 0.95] // Indigo accent (#6366F1)
                } else {
                    [0.22, 0.74, 0.97] // Sky cyan (#38BDF8)
                };
                append_wireframe_lines(&mut line_buf, &scene.triangles, wire_col);
            }

            let pipeline_arc = Arc::clone(&self.pipeline);
            let failed_arc = Arc::clone(&self.gl_failed);
            let cb = eframe::egui_glow::CallbackFn::new(move |info, glow_painter| {
                let gl = glow_painter.gl();
                let mut guard = pipeline_arc.lock().unwrap();
                if guard.is_none() {
                    match GlowPipeline::create(gl) {
                        Ok(p) => *guard = Some(p),
                        Err(_) => {
                            *failed_arc.lock().unwrap() = true;
                            return;
                        }
                    }
                }
                let Some(pipe) = guard.as_ref() else {
                    return;
                };

                let vp = info.viewport_in_pixels();
                let clip = info.clip_rect_in_pixels();

                unsafe {
                    gl.viewport(vp.left_px, vp.from_bottom_px, vp.width_px, vp.height_px);
                    gl.enable(glow::SCISSOR_TEST);
                    gl.scissor(
                        clip.left_px,
                        clip.from_bottom_px,
                        clip.width_px,
                        clip.height_px,
                    );

                    gl.enable(glow::DEPTH_TEST);
                    gl.depth_func(glow::LESS);
                    gl.depth_mask(true);
                    gl.clear_depth_f32(1.0);
                    gl.clear(glow::DEPTH_BUFFER_BIT);

                    if !tri_buf.is_empty() {
                        pipe.draw_buffer(gl, &mvp, &tri_buf, glow::TRIANGLES, false);
                    }
                    if !line_buf.is_empty() {
                        pipe.draw_buffer(gl, &mvp, &line_buf, glow::LINES, true);
                    }

                    // Strictly restore GL state so egui never corrupts
                    gl.disable(glow::DEPTH_TEST);
                    gl.bind_buffer(glow::ARRAY_BUFFER, None);
                    gl.bind_vertex_array(None);
                    gl.use_program(None);
                }
            });

            painter.add(egui::PaintCallback {
                rect,
                callback: Arc::new(cb),
            });
        } else {
            render_software_fallback(&painter, rect, &mvp, &scene.triangles, &all_lines, cam);
        }

        // Crisp 2D overlays on top: axis labels + markers + HUD hint
        if cam.show_axes {
            let axis_len = radius * 1.1;
            for (end, col, lbl) in [
                ([axis_len, 0.0, 0.0], theme::DANGER, "X"),
                ([0.0, axis_len, 0.0], theme::SUCCESS, "Y"),
                ([0.0, 0.0, axis_len], theme::INFO, "Z"),
            ] {
                if let Some((e, _)) = project_point(&mvp, rect, end) {
                    painter.text(
                        e + Vec2::new(4.0, -4.0),
                        Align2::LEFT_BOTTOM,
                        lbl,
                        FontId::monospace(10.5),
                        col,
                    );
                }
            }
        }

        if cam.show_markers {
            for m in &scene.markers {
                if let Some((pos, _)) = project_point(&mvp, rect, m.position) {
                    painter.circle_filled(pos, m.radius, m.color);
                    painter.circle_stroke(pos, m.radius, Stroke::new(1.0_f32, Color32::BLACK));
                    if m.show_label {
                        painter.text(
                            pos + Vec2::new(m.radius + 3.0, -5.0),
                            Align2::LEFT_BOTTOM,
                            &m.label,
                            FontId::monospace(10.5),
                            m.color,
                        );
                    }
                }
            }
        }

        let hint = if cam.ortho_25d {
            "2.5D Ortho Lock (XY)  ·  Drag: Pan  ·  Scroll: Zoom"
        } else {
            "LMB: Orbit  ·  RMB/MMB: Pan  ·  Scroll: Zoom"
        };
        painter.text(
            rect.left_bottom() + Vec2::new(10.0, -8.0),
            Align2::LEFT_BOTTOM,
            hint,
            FontId::proportional(11.0),
            theme::TEXT_MUTED,
        );

        let renderer_tag = if gl_ok { "GL 3.3" } else { "SW" };
        painter.text(
            rect.right_bottom() + Vec2::new(-10.0, -8.0),
            Align2::RIGHT_BOTTOM,
            renderer_tag,
            FontId::monospace(10.0),
            theme::TEXT_MUTED,
        );

        rect
    }
}

pub fn project_point(mvp: &Mat4, rect: Rect, p: [f32; 3]) -> Option<(Pos2, f32)> {
    let clip = *mvp * Vec4::new(p[0], p[1], p[2], 1.0);
    if clip.w <= 1e-4 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    if ndc.z < -1.0 || ndc.z > 1.0 {
        return None;
    }
    let sx = rect.left() + (ndc.x * 0.5 + 0.5) * rect.width();
    let sy = rect.top() + (0.5 - ndc.y * 0.5) * rect.height();
    Some((Pos2::new(sx, sy), ndc.z))
}

fn append_grid_lines(out: &mut Vec<ViewportLine>, center: Vec3, radius: f32, grid_y: f32) {
    let step = (radius * 0.45).clamp(0.5, 4.0);
    let half = 6;
    let col = [0.16, 0.20, 0.29];
    let span = half as f32 * step;
    for i in -half..=half {
        let offset = i as f32 * step;
        out.push(ViewportLine {
            a: [center.x + offset, grid_y, center.z - span],
            b: [center.x + offset, grid_y, center.z + span],
            color: col,
        });
        out.push(ViewportLine {
            a: [center.x - span, grid_y, center.z + offset],
            b: [center.x + span, grid_y, center.z + offset],
            color: col,
        });
    }
}

fn append_axis_lines(out: &mut Vec<ViewportLine>, axis_len: f32) {
    let o = [0.0, 0.0, 0.0];
    out.push(ViewportLine {
        a: o,
        b: [axis_len, 0.0, 0.0],
        color: [0.94, 0.27, 0.27],
    });
    out.push(ViewportLine {
        a: o,
        b: [0.0, axis_len, 0.0],
        color: [0.13, 0.77, 0.37],
    });
    out.push(ViewportLine {
        a: o,
        b: [0.0, 0.0, axis_len],
        color: [0.22, 0.74, 0.97],
    });
}

fn pack_triangles(tris: &[ViewportTriangle]) -> Vec<f32> {
    let mut buf = Vec::with_capacity(tris.len() * 27);
    for t in tris {
        for v in [t.a, t.b, t.c] {
            buf.extend_from_slice(&v);
            buf.extend_from_slice(&t.normal);
            buf.extend_from_slice(&t.color);
        }
    }
    buf
}

fn pack_lines(lines: &[ViewportLine]) -> Vec<f32> {
    let mut buf = Vec::with_capacity(lines.len() * 18);
    let n = [0.0_f32, 1.0, 0.0];
    for l in lines {
        buf.extend_from_slice(&l.a);
        buf.extend_from_slice(&n);
        buf.extend_from_slice(&l.color);
        buf.extend_from_slice(&l.b);
        buf.extend_from_slice(&n);
        buf.extend_from_slice(&l.color);
    }
    buf
}

fn append_wireframe_lines(buf: &mut Vec<f32>, tris: &[ViewportTriangle], col: [f32; 3]) {
    let n = [0.0_f32, 1.0, 0.0];
    buf.reserve(tris.len() * 54);
    for t in tris {
        for (u, v) in [(t.a, t.b), (t.b, t.c), (t.c, t.a)] {
            buf.extend_from_slice(&u);
            buf.extend_from_slice(&n);
            buf.extend_from_slice(&col);
            buf.extend_from_slice(&v);
            buf.extend_from_slice(&n);
            buf.extend_from_slice(&col);
        }
    }
}

fn render_software_fallback(
    painter: &egui::Painter,
    rect: Rect,
    mvp: &Mat4,
    tris: &[ViewportTriangle],
    lines: &[ViewportLine],
    cam: &ViewportCameraState,
) {
    for l in lines {
        if let (Some((pa, _)), Some((pb, _))) =
            (project_point(mvp, rect, l.a), project_point(mvp, rect, l.b))
        {
            let col = Color32::from_rgb(
                (l.color[0].clamp(0.0, 1.0) * 255.0) as u8,
                (l.color[1].clamp(0.0, 1.0) * 255.0) as u8,
                (l.color[2].clamp(0.0, 1.0) * 255.0) as u8,
            );
            painter.line_segment([pa, pb], Stroke::new(1.1_f32, col));
        }
    }

    let light_dir = Vec3::new(0.45, 0.85, 0.55).normalize();
    let mut projected: Vec<(f32, [Pos2; 3], Color32)> = Vec::with_capacity(tris.len());
    for t in tris {
        if let (Some((pa, za)), Some((pb, zb)), Some((pc, zc))) = (
            project_point(mvp, rect, t.a),
            project_point(mvp, rect, t.b),
            project_point(mvp, rect, t.c),
        ) {
            let avg_z = (za + zb + zc) / 3.0;
            let n = Vec3::from_array(t.normal).normalize_or_zero();
            let shade = 0.30 + 0.70 * n.dot(light_dir).abs().clamp(0.0, 1.0);
            let fill = Color32::from_rgb(
                (t.color[0] * shade * 255.0).clamp(0.0, 255.0) as u8,
                (t.color[1] * shade * 255.0).clamp(0.0, 255.0) as u8,
                (t.color[2] * shade * 255.0).clamp(0.0, 255.0) as u8,
            );
            projected.push((avg_z, [pa, pb, pc], fill));
        }
    }
    projected.sort_by(|a, b| b.0.total_cmp(&a.0));

    let wire_stroke = Stroke::new(
        1.0_f32,
        if cam.solid {
            Color32::from_rgba_unmultiplied(0x63, 0x66, 0xF1, 95)
        } else {
            Color32::from_rgb(0x38, 0xBD, 0xF8)
        },
    );

    for (_z, pts, fill) in projected {
        if cam.solid {
            painter.add(Shape::convex_polygon(
                pts.to_vec(),
                fill,
                if cam.wireframe { wire_stroke } else { Stroke::NONE },
            ));
        } else if cam.wireframe {
            painter.line_segment([pts[0], pts[1]], wire_stroke);
            painter.line_segment([pts[1], pts[2]], wire_stroke);
            painter.line_segment([pts[2], pts[0]], wire_stroke);
        }
    }
}

/// Helper: push wireframe edges of an axis-aligned box centered at `center` with `size`.
pub fn push_wire_box(
    out: &mut Vec<ViewportLine>,
    center: [f32; 3],
    size: [f32; 3],
    color: [f32; 3],
) {
    let hx = size[0].abs() * 0.5;
    let hy = size[1].abs() * 0.5;
    let hz = size[2].abs() * 0.5;
    let c = center;
    let corners = [
        [c[0] - hx, c[1] - hy, c[2] - hz],
        [c[0] + hx, c[1] - hy, c[2] - hz],
        [c[0] + hx, c[1] + hy, c[2] - hz],
        [c[0] - hx, c[1] + hy, c[2] - hz],
        [c[0] - hx, c[1] - hy, c[2] + hz],
        [c[0] + hx, c[1] - hy, c[2] + hz],
        [c[0] + hx, c[1] + hy, c[2] + hz],
        [c[0] - hx, c[1] + hy, c[2] + hz],
    ];
    let edges = [
        (0, 1), (1, 2), (2, 3), (3, 0),
        (4, 5), (5, 6), (6, 7), (7, 4),
        (0, 4), (1, 5), (2, 6), (3, 7),
    ];
    for (i, j) in edges {
        out.push(ViewportLine {
            a: corners[i],
            b: corners[j],
            color,
        });
    }
}

/// Helper: push a 3D octahedron diamond gizmo (for lights / spawns).
pub fn push_wire_diamond(
    out: &mut Vec<ViewportLine>,
    center: [f32; 3],
    radius: f32,
    color: [f32; 3],
) {
    let r = radius.max(0.15);
    let c = center;
    let top = [c[0], c[1] + r, c[2]];
    let bot = [c[0], c[1] - r, c[2]];
    let ring = [
        [c[0] + r, c[1], c[2]],
        [c[0], c[1], c[2] + r],
        [c[0] - r, c[1], c[2]],
        [c[0], c[1], c[2] - r],
    ];
    for i in 0..4 {
        let next = (i + 1) % 4;
        out.push(ViewportLine { a: top, b: ring[i], color });
        out.push(ViewportLine { a: bot, b: ring[i], color });
        out.push(ViewportLine { a: ring[i], b: ring[next], color });
    }
}

/// Helper: push a solid box mesh transformed by `mat`.
pub fn push_solid_box(
    out: &mut Vec<ViewportTriangle>,
    mat: Mat4,
    size: [f32; 3],
    color: [f32; 3],
) {
    let hx = size[0].abs() * 0.5;
    let hy = size[1].abs() * 0.5;
    let hz = size[2].abs() * 0.5;
    let faces: [([[f32; 3]; 4], [f32; 3]); 6] = [
        ([[-hx, -hy, hz], [hx, -hy, hz], [hx, hy, hz], [-hx, hy, hz]], [0.0, 0.0, 1.0]),
        ([[hx, -hy, -hz], [-hx, -hy, -hz], [-hx, hy, -hz], [hx, hy, -hz]], [0.0, 0.0, -1.0]),
        ([[-hx, hy, hz], [hx, hy, hz], [hx, hy, -hz], [-hx, hy, -hz]], [0.0, 1.0, 0.0]),
        ([[-hx, -hy, -hz], [hx, -hy, -hz], [hx, -hy, hz], [-hx, -hy, hz]], [0.0, -1.0, 0.0]),
        ([[hx, -hy, hz], [hx, -hy, -hz], [hx, hy, -hz], [hx, hy, hz]], [1.0, 0.0, 0.0]),
        ([[-hx, -hy, -hz], [-hx, -hy, hz], [-hx, hy, hz], [-hx, hy, -hz]], [-1.0, 0.0, 0.0]),
    ];
    for (quad, n) in faces {
        let p: Vec<[f32; 3]> = quad
            .iter()
            .map(|&v| mat.transform_point3(Vec3::from_array(v)).to_array())
            .collect();
        let wn = mat.transform_vector3(Vec3::from_array(n)).normalize_or_zero().to_array();
        out.push(ViewportTriangle { a: p[0], b: p[1], c: p[2], normal: wn, color });
        out.push(ViewportTriangle { a: p[0], b: p[2], c: p[3], normal: wn, color });
    }
}

/// Helper: push an upright 2.5D billboard quad centered at `center` with `(w, h)`.
pub fn push_upright_quad(
    out: &mut Vec<ViewportTriangle>,
    center: [f32; 3],
    w: f32,
    h: f32,
    color: [f32; 3],
) {
    let hw = w.abs() * 0.5;
    let hh = h.abs() * 0.5;
    let a = [center[0] - hw, center[1] - hh, center[2]];
    let b = [center[0] + hw, center[1] - hh, center[2]];
    let c = [center[0] + hw, center[1] + hh, center[2]];
    let d = [center[0] - hw, center[1] + hh, center[2]];
    let n = [0.0, 0.0, 1.0];
    out.push(ViewportTriangle { a, b, c, normal: n, color });
    out.push(ViewportTriangle { a, b: c, c: d, normal: n, color });
}
