use egui::{ClippedPrimitive, Color32, ImageData, Mesh, TextureId, TexturesDelta};
use std::collections::HashMap;

struct Texture {
    width: usize,
    height: usize,
    pixels: Vec<Color32>,
}

pub struct SwRenderer {
    textures: HashMap<TextureId, Texture>,
}

impl SwRenderer {
    pub fn new() -> Self {
        Self {
            textures: HashMap::new(),
        }
    }

    pub fn update_textures(&mut self, delta: &TexturesDelta) {
        for (id, image_delta) in &delta.set {
            let (w, h, src_pixels): (usize, usize, Vec<Color32>) = match &image_delta.image {
                ImageData::Color(c) => (c.width(), c.height(), c.pixels.clone()),
                ImageData::Font(f) => (f.width(), f.height(), f.srgba_pixels(None).collect()),
            };

            if let Some([px, py]) = image_delta.pos {
                if let Some(tex) = self.textures.get_mut(id) {
                    for row in 0..h {
                        let dy = py + row;
                        if dy >= tex.height {
                            break;
                        }
                        let src_off = row * w;
                        let dst_off = dy * tex.width + px;
                        let copy_w = w.min(tex.width.saturating_sub(px));
                        tex.pixels[dst_off..dst_off + copy_w]
                            .copy_from_slice(&src_pixels[src_off..src_off + copy_w]);
                    }
                }
            } else {
                self.textures.insert(
                    *id,
                    Texture {
                        width: w,
                        height: h,
                        pixels: src_pixels,
                    },
                );
            }
        }

        for id in &delta.free {
            self.textures.remove(id);
        }
    }

    pub fn render(
        &self,
        primitives: &[ClippedPrimitive],
        ppp: f32,
        buf: &mut [u32],
        width: usize,
        height: usize,
        clear_color: Color32,
    ) {
        let clear_u32 = ((clear_color.r() as u32) << 16)
            | ((clear_color.g() as u32) << 8)
            | (clear_color.b() as u32);
        buf.fill(clear_u32);

        for ClippedPrimitive {
            clip_rect,
            primitive,
        } in primitives
        {
            let egui::epaint::Primitive::Mesh(mesh) = primitive else {
                continue;
            };

            let clip_min_x = ((clip_rect.min.x * ppp).floor() as i32).max(0);
            let clip_min_y = ((clip_rect.min.y * ppp).floor() as i32).max(0);
            let clip_max_x = ((clip_rect.max.x * ppp).ceil() as i32).min(width as i32);
            let clip_max_y = ((clip_rect.max.y * ppp).ceil() as i32).min(height as i32);

            if clip_min_x >= clip_max_x || clip_min_y >= clip_max_y {
                continue;
            }

            let tex = self.textures.get(&mesh.texture_id);
            self.draw_mesh(
                mesh,
                tex,
                ppp,
                buf,
                width,
                clip_min_x,
                clip_min_y,
                clip_max_x,
                clip_max_y,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_mesh(
        &self,
        mesh: &Mesh,
        tex: Option<&Texture>,
        ppp: f32,
        buf: &mut [u32],
        buf_w: usize,
        cmin_x: i32,
        cmin_y: i32,
        cmax_x: i32,
        cmax_y: i32,
    ) {
        for tri in mesh.indices.chunks_exact(3) {
            let v0 = &mesh.vertices[tri[0] as usize];
            let v1 = &mesh.vertices[tri[1] as usize];
            let v2 = &mesh.vertices[tri[2] as usize];

            let x0 = v0.pos.x * ppp;
            let y0 = v0.pos.y * ppp;
            let x1 = v1.pos.x * ppp;
            let y1 = v1.pos.y * ppp;
            let x2 = v2.pos.x * ppp;
            let y2 = v2.pos.y * ppp;

            let area = (x1 - x0) * (y2 - y0) - (y1 - y0) * (x2 - x0);
            if area.abs() < 1e-4 {
                continue;
            }
            let inv_area = 1.0 / area;

            let min_x = (x0.min(x1).min(x2).floor() as i32).max(cmin_x);
            let max_x = (x0.max(x1).max(x2).ceil() as i32).min(cmax_x);
            let min_y = (y0.min(y1).min(y2).floor() as i32).max(cmin_y);
            let max_y = (y0.max(y1).max(y2).ceil() as i32).min(cmax_y);

            if min_x >= max_x || min_y >= max_y {
                continue;
            }

            let flat_color = v0.color == v1.color && v1.color == v2.color;
            let no_tex = tex.is_none()
                || (v0.uv == egui::epaint::WHITE_UV
                    && v1.uv == egui::epaint::WHITE_UV
                    && v2.uv == egui::epaint::WHITE_UV);

            if flat_color && no_tex {
                let c = v0.color;
                if c.a() == 0 {
                    continue;
                }
                // Simple barycentric fill for flat triangles
                let c_u32 = ((c.r() as u32) << 16) | ((c.g() as u32) << 8) | (c.b() as u32);
                let has_alpha = c.a() < 255;
                for py in min_y..max_y {
                    let y = py as f32 + 0.5;
                    let row_off = py as usize * buf_w;
                    for px in min_x..max_x {
                        let x = px as f32 + 0.5;
                        let w0 = ((x1 - x) * (y2 - y) - (y1 - y) * (x2 - x)) * inv_area;
                        let w1 = ((x2 - x) * (y0 - y) - (y2 - y) * (x0 - x)) * inv_area;
                        let w2 = 1.0 - w0 - w1;
                        if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                            if has_alpha {
                                blend_pixel(&mut buf[row_off + px as usize], c);
                            } else {
                                buf[row_off + px as usize] = c_u32;
                            }
                        }
                    }
                }
            } else {
                let t = tex.unwrap();
                let tw = t.width as f32;
                let th = t.height as f32;
                let tw_i = t.width as i32 - 1;
                let th_i = t.height as i32 - 1;

                for py in min_y..max_y {
                    let y = py as f32 + 0.5;
                    let row_off = py as usize * buf_w;
                    for px in min_x..max_x {
                        let x = px as f32 + 0.5;
                        let w0 = ((x1 - x) * (y2 - y) - (y1 - y) * (x2 - x)) * inv_area;
                        let w1 = ((x2 - x) * (y0 - y) - (y2 - y) * (x0 - x)) * inv_area;
                        let w2 = 1.0 - w0 - w1;
                        if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                            let u = (v0.uv.x * w0 + v1.uv.x * w1 + v2.uv.x * w2).clamp(0.0, 1.0);
                            let v = (v0.uv.y * w0 + v1.uv.y * w1 + v2.uv.y * w2).clamp(0.0, 1.0);

                            let tx = ((u * tw).floor() as i32).clamp(0, tw_i) as usize;
                            let ty = ((v * th).floor() as i32).clamp(0, th_i) as usize;
                            let tc = t.pixels[ty * t.width + tx];
                            if tc.a() == 0 {
                                continue;
                            }

                            let vc = if flat_color {
                                v0.color
                            } else {
                                let r = (v0.color.r() as f32 * w0
                                    + v1.color.r() as f32 * w1
                                    + v2.color.r() as f32 * w2)
                                    .round()
                                    .clamp(0.0, 255.0) as u8;
                                let g = (v0.color.g() as f32 * w0
                                    + v1.color.g() as f32 * w1
                                    + v2.color.g() as f32 * w2)
                                    .round()
                                    .clamp(0.0, 255.0) as u8;
                                let b = (v0.color.b() as f32 * w0
                                    + v1.color.b() as f32 * w1
                                    + v2.color.b() as f32 * w2)
                                    .round()
                                    .clamp(0.0, 255.0) as u8;
                                let a = (v0.color.a() as f32 * w0
                                    + v1.color.a() as f32 * w1
                                    + v2.color.a() as f32 * w2)
                                    .round()
                                    .clamp(0.0, 255.0) as u8;
                                Color32::from_rgba_premultiplied(r, g, b, a)
                            };

                            let src = mul_color(tc, vc);
                            if src.a() > 0 {
                                blend_pixel(&mut buf[row_off + px as usize], src);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[inline(always)]
fn mul_color(a: Color32, b: Color32) -> Color32 {
    if b == Color32::WHITE {
        return a;
    }
    if a == Color32::WHITE {
        return b;
    }
    let r = ((a.r() as u16 * b.r() as u16 + 127) / 255) as u8;
    let g = ((a.g() as u16 * b.g() as u16 + 127) / 255) as u8;
    let bl = ((a.b() as u16 * b.b() as u16 + 127) / 255) as u8;
    let al = ((a.a() as u16 * b.a() as u16 + 127) / 255) as u8;
    Color32::from_rgba_premultiplied(r, g, bl, al)
}

// Fast scanline fill for flat triangles (no texture, uniform color).
// Much faster than per-pixel barycentric for large rects/panels.
fn fill_flat_triangle(
    buf: &mut [u32],
    buf_w: usize,
    xs: [f32; 3],
    ys: [f32; 3],
    c: Color32,
    min_x: i32,
    min_y: i32,
    max_x: i32,
    max_y: i32,
) {
    // Sort vertices by Y
    let mut verts = [(xs[0], ys[0]), (xs[1], ys[1]), (xs[2], ys[2])];
    verts.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
    let (x0, y0) = verts[0];
    let (x1, y1) = verts[1];
    let (x2, y2) = verts[2];

    let y_start = min_y as f32 + 0.5;

    // Determine left and right edges for the two halves
    // Top half: y in [y0, y1) -> left: x0->x1, right: x0->x2
    // Bottom half: y in [y1, y2] -> left: x1->x2, right: x0->x2
    // But we need to check which is actually left/right based on X

    let mut dx_left_top = 0.0;
    let mut dx_right_top = 0.0;
    let mut dx_left_bot = 0.0;
    let mut dx_right_bot = 0.0;

    if y1 != y0 {
        dx_left_top = (x1 - x0) / (y1 - y0);
    }
    if y2 != y0 {
        dx_right_top = (x2 - x0) / (y2 - y0);
    }
    if y2 != y1 {
        dx_left_bot = (x2 - x1) / (y2 - y1);
        dx_right_bot = (x2 - x1) / (y2 - y1);
    }

    // Determine correct left/right for top half
    // We need to figure out which edge is left/right at y_start
    let x_at_start_01 = if y1 != y0 { x0 + (y_start - y0) * dx_left_top } else { x0 };
    let x_at_start_02 = if y2 != y0 { x0 + (y_start - y0) * dx_right_top } else { x0 };
    let mut xl_top = x_at_start_01.min(x_at_start_02);
    let mut xr_top = x_at_start_01.max(x_at_start_02);

    // For bottom half
    let y_bot_start = if y1 > y0 { y1 } else { y_start };
    let x_at_bot_12 = if y2 != y1 { x1 + (y_bot_start - y1) * dx_left_bot } else { x1 };
    let x_at_bot_02 = if y2 != y0 { x0 + (y_bot_start - y0) * dx_right_top } else { x0 };
    let mut xl_bot = x_at_bot_12.min(x_at_bot_02);
    let mut xr_bot = x_at_bot_12.max(x_at_bot_02);

    // Determine which slopes correspond to left/right edges
    let dxl_top = if xl_top == x_at_start_01 { dx_left_top } else { dx_right_top };
    let dxr_top = if xr_top == x_at_start_01 { dx_left_top } else { dx_right_top };
    let dxl_bot = if xl_bot == x_at_bot_12 { dx_left_bot } else { dx_right_bot };
    let dxr_bot = if xr_bot == x_at_bot_12 { dx_left_bot } else { dx_right_bot };

    let c_u32 = ((c.r() as u32) << 16) | ((c.g() as u32) << 8) | (c.b() as u32);
    let has_alpha = c.a() < 255;

    // Top half
    let y1_i = y1.ceil() as i32;
    for py in min_y..y1_i.min(max_y) {
        let _y = py as f32 + 0.5;
        let px_start = xl_top.ceil() as i32;
        let px_end = xr_top.floor() as i32;

        // Clamp to valid pixel range, ensure start/end are >= 0
        let start = px_start.max(min_x).min(max_x).max(0);
        let end = px_end.max(min_x).min(max_x).max(0);
        if start < end {
            let row_off = py as usize * buf_w;
            let start_usize = start as usize;
            let end_usize = end as usize;
            if has_alpha {
                for px in start_usize..end_usize {
                    blend_pixel(&mut buf[row_off + px], c);
                }
            } else {
                buf[row_off + start_usize..row_off + end_usize].fill(c_u32);
            }
        }

        xl_top += dxl_top;
        xr_top += dxr_top;
    }

    // Bottom half
    for py in y1_i..max_y {
        let _y = py as f32 + 0.5;
        let px_start = xl_bot.ceil() as i32;
        let px_end = xr_bot.floor() as i32;

        let start = px_start.max(min_x).min(max_x).max(0);
        let end = px_end.max(min_x).min(max_x).max(0);
        if start < end {
            let row_off = py as usize * buf_w;
            let start_usize = start as usize;
            let end_usize = end as usize;
            if has_alpha {
                for px in start_usize..end_usize {
                    blend_pixel(&mut buf[row_off + px], c);
                }
            } else {
                buf[row_off + start_usize..row_off + end_usize].fill(c_u32);
            }
        }

        xl_bot += dxl_bot;
        xr_bot += dxr_bot;
    }
}
     
#[inline(always)]
fn blend_pixel(dst: &mut u32, src: Color32) {
    let sa = src.a();
    if sa == 255 {
        *dst = ((src.r() as u32) << 16) | ((src.g() as u32) << 8) | (src.b() as u32);
        return;
    }
    let inv = 255 - sa as u32;
    let dr = (*dst >> 16) & 0xFF;
    let dg = (*dst >> 8) & 0xFF;
    let db = *dst & 0xFF;

    let r = (src.r() as u32 + (dr * inv + 127) / 255).min(255);
    let g = (src.g() as u32 + (dg * inv + 127) / 255).min(255);
    let b = (src.b() as u32 + (db * inv + 127) / 255).min(255);
    *dst = (r << 16) | (g << 8) | b;
}
