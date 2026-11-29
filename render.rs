use core::fmt::Write;
use forge::imgui::{DrawList, color};
use forge::sys::imgui::{ImDrawFlags, ImVec2};

use crate::buffer::StringBuffer;
use crate::config::PluginConfig;
use crate::monster::{MonsterDisplay, MonsterPointerList};
use crate::names::{get_monster_cn_name, get_monster_en_name};

// ==========================================
// 绘制逻辑
// ==========================================

pub fn draw_outlined_text(
    draw_list: &DrawList,
    pos: ImVec2,
    text_col: forge::sys::imgui::ImU32,
    outline_col: forge::sys::imgui::ImU32,
    font_outline: bool,
    font_size: f32,
    text: &str,
) {
    if draw_list.raw().is_null() {
        return;
    }
    let font_opt = unsafe { crate::font::CHINESE_FONT };

    let draw_single_text = |p: ImVec2, col: forge::sys::imgui::ImU32| {
        if let Some(ref font) = font_opt {
            if !font.raw().is_null() {
                draw_list.add_text_with_font(font, font_size, p, col, text);
                return;
            }
        }
        draw_list.add_text(p, col, text);
    };

    if font_outline {
        let offsets = [
            (-1.0, 0.0),
            (1.0, 0.0),
            (0.0, -1.0),
            (0.0, 1.0),
            (-1.0, -1.0),
            (1.0, -1.0),
            (-1.0, 1.0),
            (1.0, 1.0),
        ];
        for (dx, dy) in offsets {
            draw_single_text(ImVec2::new(pos.x + dx, pos.y + dy), outline_col);
        }
    }

    draw_single_text(pos, text_col);
}

pub fn draw_debug_hud(
    _heap: u32,
    list_ptr: *const MonsterPointerList,
    cooldown: u32,
    valid_count: usize,
    extra_log: Option<&str>,
) {
    let draw_list = DrawList::foreground();
    if draw_list.raw().is_null() {
        return;
    }

    let text_yellow = color(255, 230, 80, 240);
    let bg_color = color(0, 0, 0, 160);

    let mut buf = StringBuffer::<256>::new();
    let ptr_val = list_ptr as usize as u32;

    // 获取当前屏幕视口分辨率 (优先通过 ImGuiIO::DisplaySize 获取，比 Viewport 更通用稳定)
    let (scr_w, scr_h) = unsafe {
        let io = forge::sys::imgui::igGetIO_Nil();
        if !io.is_null() {
            ((*io).DisplaySize.x, (*io).DisplaySize.y)
        } else {
            (0.0, 0.0)
        }
    };

    let mode = crate::oe::get_operation_mode();
    let mode_str = match mode {
        crate::oe::OperationMode::Docked => "Docked",
        crate::oe::OperationMode::Handheld => "Handheld",
    };

    if let Some(extra) = extra_log {
        let _ = write!(
            buf,
            "[DEBUG] Mode:{} Scr:{:.0}x{:.0} | Ptr:0x{:X} | Cd:{} | M:{} | {}",
            mode_str, scr_w, scr_h, ptr_val, cooldown, valid_count, extra
        );
    } else {
        let _ = write!(
            buf,
            "[DEBUG] Mode:{} Scr:{:.0}x{:.0} | Ptr:0x{:X} | Cd:{} | M:{}",
            mode_str, scr_w, scr_h, ptr_val, cooldown, valid_count
        );
    }

    // 每个英文字符宽约 7~8 像素，据此动态估算背景框宽度
    let text_str = buf.as_str();
    let estimated_width = (text_str.len() as f32 * 7.5 + 24.0).max(560.0);

    draw_list.add_rect_filled(
        ImVec2::new(8.0, 8.0),
        ImVec2::new(8.0 + estimated_width, 28.0),
        bg_color,
        2.0,
    );
    draw_list.add_text(ImVec2::new(12.0, 10.0), text_yellow, text_str);
}

// ==========================================
// DMC5 style boss bar (thin glowing blue line)
// ==========================================

const DMC_SLOTS: usize = 10;

struct DmcState {
    clock: f32,
    dt: f32,
    last: [f32; DMC_SLOTS],
    trail: [f32; DMC_SLOTS],
    delay: [f32; DMC_SLOTS],
    flash: [f32; DMC_SLOTS],
}

static mut DMC: DmcState = DmcState {
    clock: 0.0,
    dt: 0.016,
    last: [1.0; DMC_SLOTS],
    trail: [1.0; DMC_SLOTS],
    delay: [0.0; DMC_SLOTS],
    flash: [0.0; DMC_SLOTS],
};

/// Called once per frame: reads the frame time and advances the animation clock.
fn dmc_begin_frame() {
    let raw_dt = unsafe {
        let io = forge::sys::imgui::igGetIO_Nil();
        if io.is_null() { 0.016 } else { (*io).DeltaTime }
    };
    // Comparisons are false for NaN, so a bad value falls back to ~60 FPS
    let dt = if raw_dt > 0.0 && raw_dt < 0.25 { raw_dt } else { 0.016 };
    let st = unsafe { &mut *core::ptr::addr_of_mut!(DMC) };
    st.dt = dt;
    st.clock += dt;
    if st.clock > 1000.0 {
        st.clock -= 1000.0;
    }
}

#[inline]
fn tri01(t: f32) -> f32 {
    let f = t - (t as i32) as f32;
    if f < 0.5 { f * 2.0 } else { 2.0 - f * 2.0 }
}

#[inline]
fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

#[inline]
fn rand01(x: u32) -> f32 {
    (hash_u32(x) & 0xFFFF) as f32 / 65535.0
}

#[inline]
fn alpha(base: u8, s: f32) -> u8 {
    let v = base as f32 * s;
    if v >= 255.0 { 255 } else if v <= 0.0 { 0 } else { v as u8 }
}

#[inline]
fn mix_u8(c: u8, to: u8, t: f32) -> u8 {
    let t = t.clamp(0.0, 1.0);
    (c as f32 + (to as f32 - c as f32) * t) as u8
}

/// Hexagon with pointed left/right ends (convex, drawn clockwise).
fn body_poly(dl: &DrawList, x0: f32, x1: f32, y: f32, h: f32, taper: f32, col: forge::sys::imgui::ImU32) {
    if x1 - x0 < 1.0 {
        return;
    }
    let k = taper.min((x1 - x0) * 0.5);
    let pts = [
        ImVec2::new(x0, y),
        ImVec2::new(x0 + k, y - h),
        ImVec2::new(x1 - k, y - h),
        ImVec2::new(x1, y),
        ImVec2::new(x1 - k, y + h),
        ImVec2::new(x0 + k, y + h),
    ];
    dl.add_convex_poly_filled(&pts, col);
}

fn draw_dmc5_bar(
    dl: &DrawList,
    cfg: &PluginConfig,
    m: &MonsterDisplay,
    slot: usize,
    x0: f32,
    bar_w: f32,
    bar_top: f32,
    bar_h: f32,
    scale: f32,
) {
    if slot >= DMC_SLOTS || bar_w < 8.0 {
        return;
    }
    let st = unsafe { &mut *core::ptr::addr_of_mut!(DMC) };

    let ratio = if m.max_hp > 0 {
        (m.hp as f32 / m.max_hp as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };

    // --- damage trail / hit flash state ---
    if ratio < st.last[slot] - 0.0005 {
        st.delay[slot] = 0.35;
        st.flash[slot] = 1.0;
    }
    if ratio > st.trail[slot] {
        st.trail[slot] = ratio; // healing or a different monster in this slot
    }
    st.last[slot] = ratio;
    if st.delay[slot] > 0.0 {
        st.delay[slot] -= st.dt;
    } else {
        let t = st.trail[slot] - 0.6 * st.dt;
        st.trail[slot] = if t < ratio { ratio } else { t };
    }
    st.flash[slot] = (st.flash[slot] - 3.5 * st.dt).max(0.0);

    let trail = st.trail[slot];
    let flash = st.flash[slot];
    let clock = st.clock;

    // --- geometry ---
    let h = (bar_h * 0.5).max(1.0);
    let y = bar_top + bar_h * 0.5;
    let x1 = x0 + bar_w;
    let taper = (h * 8.0).min(bar_w * 0.25).max(2.0);

    let drain_from_right = if cfg.mirror { !cfg.reverse_drain } else { cfg.reverse_drain };
    let range = |r: f32| -> (f32, f32) {
        let w = bar_w * r;
        if drain_from_right { (x1 - w, x1) } else { (x0, x0 + w) }
    };
    let (fl, fr) = range(ratio);
    let (tl, tr) = range(trail);

    // --- colours ---
    let (br, bg, bb) = (cfg.green_r, cfg.green_g, cfg.green_b);
    let ga = cfg.green_a;
    let dim = if m.in_current_map { 1.0 } else { 0.45 };
    let pulse = 0.82 + 0.18 * tri01(clock * 1.3);

    // 1. optional backdrop, empty slot
    if cfg.bg_a > 0 {
        body_poly(dl, x0, x1, y, h * 1.5, taper, color(cfg.bg_r, cfg.bg_g, cfg.bg_b, cfg.bg_a));
    }
    body_poly(dl, x0, x1, y, h, taper, color(cfg.red_r, cfg.red_g, cfg.red_b, cfg.red_a));

    // 2. white damage trail (shrinks after a short delay)
    if trail > ratio + 0.002 {
        body_poly(dl, tl, tr, y, h, taper, color(232, 238, 255, alpha(230, dim)));
    }

    if ratio > 0.0 && fr - fl > 1.0 {
        // 3. glow layers
        let layers: [(f32, f32); 3] = [(3.4, 0.10), (2.4, 0.18), (1.6, 0.30)];
        for (k, s) in layers {
            let a = alpha(ga, s * pulse * dim * (1.0 + flash));
            body_poly(dl, fl, fr, y, h * k, taper * 1.2, color(br, bg, bb, a));
        }

        // 4. main body (brightens on hit)
        body_poly(
            dl, fl, fr, y, h, taper,
            color(mix_u8(br, 255, flash * 0.5), mix_u8(bg, 255, flash * 0.5), mix_u8(bb, 255, flash * 0.5), alpha(ga, dim)),
        );

        // 5. bright core line
        let core_h = (h * 0.35).max(0.8 * scale);
        body_poly(
            dl, fl, fr, y, core_h, taper,
            color(mix_u8(br, 255, 0.75), mix_u8(bg, 255, 0.75), mix_u8(bb, 255, 0.75), alpha(255, dim)),
        );

        // 6. thorny crystal spikes along both edges (re-rolled ~14x per second)
        let step = (7.0 * scale).max(4.0);
        let n = (((fr - fl) / step) as usize).min(240);
        let bucket = (clock * 14.0) as u32;
        let spike_col = color(mix_u8(br, 255, 0.45), mix_u8(bg, 255, 0.45), mix_u8(bb, 255, 0.45), alpha(ga, 0.7 * dim));
        for i in 0..n {
            let seed = (i as u32).wrapping_mul(2_654_435_761) ^ bucket.wrapping_mul(40_503) ^ ((slot as u32) << 24);
            let cx = fl + (i as f32 + 0.5) * step;
            let edge = (((cx - fl).min(fr - cx)) / taper).min(1.0);
            let w = step * 0.42;
            let base_off = h * 0.6 * edge;

            let r_top = rand01(seed);
            if r_top >= 0.3 {
                let sh = h * (0.5 + 1.6 * r_top) * edge;
                if sh >= 0.5 {
                    dl.add_triangle_filled(
                        ImVec2::new(cx - w, y - base_off),
                        ImVec2::new(cx, y - base_off - sh),
                        ImVec2::new(cx + w, y - base_off),
                        spike_col,
                    );
                }
            }

            let r_bot = rand01(seed ^ 0x9E37_79B9);
            if r_bot >= 0.3 {
                let sh = h * (0.5 + 1.6 * r_bot) * edge;
                if sh >= 0.5 {
                    dl.add_triangle_filled(
                        ImVec2::new(cx - w, y + base_off),
                        ImVec2::new(cx, y + base_off + sh),
                        ImVec2::new(cx + w, y + base_off),
                        spike_col,
                    );
                }
            }
        }
    }
}

pub fn draw_hp_overlay(monsters: &[MonsterDisplay], cfg: &PluginConfig) {
    let draw_list = DrawList::foreground();
    if draw_list.raw().is_null() {
        return;
    }

    let scale = crate::oe::get_mode_scale();
    dmc_begin_frame();

    let start_x = cfg.pos_x * scale;
    let mut current_y = cfg.pos_y * scale;
    let bar_width = cfg.bar_width * scale;
    let bar_height = cfg.bar_height * scale;
    let row_spacing = cfg.row_spacing * scale;
    let font_size = cfg.font_size * scale;
    let text_offset_y = cfg.text_offset_y * scale;

    let bg_color = color(cfg.bg_r, cfg.bg_g, cfg.bg_b, cfg.bg_a);
    let border_color = color(cfg.border_r, cfg.border_g, cfg.border_b, cfg.border_a);
    let red_lost = color(cfg.red_r, cfg.red_g, cfg.red_b, cfg.red_a);
    let green_remain = color(cfg.green_r, cfg.green_g, cfg.green_b, cfg.green_a);

    let text_color = color(cfg.font_color_r, cfg.font_color_g, cfg.font_color_b, cfg.font_color_a);
    let text_away_color = color(
        cfg.font_color_r.saturating_sub(60),
        cfg.font_color_g.saturating_sub(60),
        cfg.font_color_b.saturating_sub(60),
        cfg.font_color_a.saturating_sub(50).max(120),
    );
    let outline_color = color(
        cfg.outline_color_r,
        cfg.outline_color_g,
        cfg.outline_color_b,
        cfg.outline_color_a,
    );

    // MHGU 原生古代猎人图腾点阵数据 (16 行 × 12 列)
    // 位 11~0 分别代表第 0~11 列的点亮状态
    const TOTEM_PATTERN: [u16; 16] = [
        0xFF6, // row  0: ########.##.
        0xFF0, // row  1: ########....
        0xC30, // row  2: ##....##....
        0xDB6, // row  3: ##.##.##.##.
        0xCB6, // row  4: ##..#.##.##.
        0xFB0, // row  5: #####.##....
        0x030, // row  6: ......##....
        0x1B6, // row  7: ...##.##.##.
        0x1B6, // row  8: ...##.##.##.
        0x030, // row  9: ......##....
        0xFB0, // row 10: #####.##....
        0xCB6, // row 11: ##..#.##.##.
        0xDB6, // row 12: ##.##.##.##.
        0xC30, // row 13: ##....##....
        0xFF0, // row 14: ########....
        0xFF6, // row 15: ########.##.
    ];

    for (mi, m) in monsters.iter().enumerate() {
        let bar_top = current_y;
        let bar_bottom = bar_top + bar_height;

        if cfg.dmc5_style {
            // ========================================================
            // DMC5 boss bar: thin glowing line, name above it
            // ========================================================
            draw_dmc5_bar(&draw_list, cfg, m, mi, start_x, bar_width, bar_top, bar_height, scale);

            if cfg.font_color_a > 0 {
                let name = if cfg.use_english {
                    get_monster_en_name(m.id)
                } else {
                    get_monster_cn_name(m.id)
                };
                let label_color = if m.in_current_map { text_color } else { text_away_color };
                let text_y = bar_top - font_size - 6.0 * scale + text_offset_y;
                draw_outlined_text(
                    &draw_list,
                    ImVec2::new(start_x, text_y),
                    label_color,
                    outline_color,
                    cfg.font_outline,
                    font_size,
                    name,
                );
            }
        } else if cfg.native_style {
            // ========================================================
            // 怪物猎人GU (MHGU) 原生点阵 UI 风格 (优化图腾渲染与防透色)
            // ========================================================
            let cell = bar_height / 16.0;

            let totem_block_w = cell * 8.0;
            let bar_actual_w = (bar_width - totem_block_w).max(40.0);
            let (bar_start_x, bar_end_x) = if cfg.mirror {
                (start_x, start_x + bar_width - totem_block_w)
            } else {
                (start_x + totem_block_w, start_x + bar_width)
            };

            // 原生 UI 青蓝荧光色彩体系 (从配置读取 RGB 与 Alpha 透明度)
            let col_cyan_glow = color(cfg.totem_r, cfg.totem_g, cfg.totem_b, cfg.totem_a);
            let col_cyan_bg = color(cfg.bg_r, cfg.bg_g, cfg.bg_b, cfg.bg_a);

            // 1. 底框背景
            if cfg.bg_a > 0 {
                draw_list.add_rect_filled(
                    ImVec2::new(start_x, bar_top),
                    ImVec2::new(start_x + bar_width, bar_bottom),
                    col_cyan_bg,
                    0.0,
                );
            }

            // 2. 红色损失血量底槽 (扣血时显现)
            draw_list.add_rect_filled(
                ImVec2::new(bar_start_x, bar_top),
                ImVec2::new(bar_end_x, bar_bottom),
                red_lost,
                0.0,
            );

            // 3. 绿色当前剩余血量条 (支持 reverse_drain 配置扣血方向)
            if m.max_hp > 0 && m.hp > 0 {
                let ratio = (m.hp as f32 / m.max_hp as f32).clamp(0.0, 1.0);
                let current_w = bar_actual_w * ratio;

                let drain_from_right = if cfg.mirror {
                    !cfg.reverse_drain
                } else {
                    cfg.reverse_drain
                };

                let (green_left, green_right) = if drain_from_right {
                    (bar_end_x - current_w, bar_end_x)
                } else {
                    (bar_start_x, bar_start_x + current_w)
                };

                draw_list.add_rect_filled(
                    ImVec2::new(green_left, bar_top),
                    ImVec2::new(green_right, bar_bottom),
                    green_remain,
                    0.0,
                );
            }

            // 4. 点阵渲染：图腾与上下边框
            let total_cols = ((bar_width / cell) as usize).max(12);
            for r in 0..16 {
                let row_bits = TOTEM_PATTERN[r];
                let py = bar_top + (r as f32) * cell;

                if cfg.mirror {
                    // 镜像模式：
                    // - 右侧 12 列: 水平镜像图腾
                    for c in 0..12 {
                        if ((row_bits >> (11 - c)) & 1) != 0 {
                            let px = (start_x + bar_width) - ((c + 1) as f32) * cell;
                            draw_list.add_rect_filled(
                                ImVec2::new(px, py),
                                ImVec2::new(px + cell, py + cell),
                                col_cyan_glow,
                                0.0,
                            );
                        }
                    }
                    // - 左侧延伸血条部分 (上下边框点阵延伸至图腾方块，完全填补齿孔空隙)
                    if r == 0 || r == 15 {
                        let border_cols = total_cols.saturating_sub(8);
                        for c in 0..border_cols {
                            let px = start_x + (c as f32) * cell;
                            draw_list.add_rect_filled(
                                ImVec2::new(px, py),
                                ImVec2::new(px + cell, py + cell),
                                col_cyan_glow,
                                0.0,
                            );
                        }
                    }
                } else {
                    // 常规模式：
                    // - 左侧 12 列: 正常图腾图案
                    for c in 0..12 {
                        if ((row_bits >> (11 - c)) & 1) != 0 {
                            let px = start_x + (c as f32) * cell;
                            draw_list.add_rect_filled(
                                ImVec2::new(px, py),
                                ImVec2::new(px + cell, py + cell),
                                col_cyan_glow,
                                0.0,
                            );
                        }
                    }
                    // - 右侧延伸血条部分 (从左侧图腾方块外壁一直点亮至右端)
                    if r == 0 || r == 15 {
                        for c in 8..total_cols {
                            let px = start_x + (c as f32) * cell;
                            draw_list.add_rect_filled(
                                ImVec2::new(px, py),
                                ImVec2::new(px + cell, py + cell),
                                col_cyan_glow,
                                0.0,
                            );
                        }
                    }
                }
            }

            // 5. 文字描述 (置于血槽内，支持中英文切换)
            let mut text_buf = StringBuffer::<64>::new();
            let name = if cfg.use_english {
                get_monster_en_name(m.id)
            } else {
                get_monster_cn_name(m.id)
            };
            let _ = write!(text_buf, "{}: {}/{}", name, m.hp, m.max_hp);

            let label_color = if m.in_current_map { text_color } else { text_away_color };

            let text_y = bar_top + (bar_height - font_size) * 0.5 + text_offset_y;
            let text_x = if cfg.mirror {
                start_x + 8.0 * scale
            } else {
                bar_start_x + 8.0 * scale
            };

            draw_outlined_text(
                &draw_list,
                ImVec2::new(text_x, text_y),
                label_color,
                outline_color,
                cfg.font_outline,
                font_size,
                text_buf.as_str(),
            );
        } else {
            // ========================================================
            // 极简现代扁平血条风格 (带微圆角与完整描边)
            // ========================================================
            // 1. 底层纯黑半透明背景
            draw_list.add_rect_filled(
                ImVec2::new(start_x, bar_top),
                ImVec2::new(start_x + bar_width, bar_bottom),
                bg_color,
                3.0,
            );

            // 2. 红色损失血量底槽 (全长)
            draw_list.add_rect_filled(
                ImVec2::new(start_x, bar_top),
                ImVec2::new(start_x + bar_width, bar_bottom),
                red_lost,
                3.0,
            );

            // 3. 绿色当前剩余血量条 (支持 reverse_drain 反转)
            let ratio = if m.max_hp > 0 {
                (m.hp as f32 / m.max_hp as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };

            let drain_from_right = if cfg.mirror {
                !cfg.reverse_drain
            } else {
                cfg.reverse_drain
            };

            let (green_left, green_right) = if drain_from_right {
                (start_x + bar_width * (1.0 - ratio), start_x + bar_width)
            } else {
                (start_x, start_x + bar_width * ratio)
            };

            if ratio > 0.0 {
                draw_list.add_rect_filled(
                    ImVec2::new(green_left, bar_top),
                    ImVec2::new(green_right, bar_bottom),
                    green_remain,
                    3.0,
                );
            }

            // 4. 外边框
            draw_list.add_rect(
                ImVec2::new(start_x, bar_top),
                ImVec2::new(start_x + bar_width, bar_bottom),
                border_color,
                3.0,
                1.2,
                ImDrawFlags::None,
            );

            // 5. 血条上层覆盖文字描述，支持中英文
            let mut text_buf = StringBuffer::<64>::new();
            let name = if cfg.use_english {
                get_monster_en_name(m.id)
            } else {
                get_monster_cn_name(m.id)
            };
            let _ = write!(text_buf, "{}: {}/{}", name, m.hp, m.max_hp);

            let label_color = if m.in_current_map { text_color } else { text_away_color };

            // 垂直居中于血条 (综合字体行高基准与大写字母光学中心，配合 text_offset_y 微调)
            let text_y = bar_top + (bar_height - font_size) * 0.5 + text_offset_y;
            let text_x = start_x + 8.0 * scale;

            draw_outlined_text(
                &draw_list,
                ImVec2::new(text_x, text_y),
                label_color,
                outline_color,
                cfg.font_outline,
                font_size,
                text_buf.as_str(),
            );
        }

        // 6. 部位耐久信息展示 (根据配置与部位状态自适应排版)
        let label_color = if m.in_current_map { text_color } else { text_away_color };
        if cfg.show_parts && m.part_count > 0 {
            let part_font_size = (font_size * 0.72).max(11.0);
            let mut part_buf = StringBuffer::<128>::new();
            let mut part_y = bar_bottom + 3.0 * scale;
            let part_x = start_x + 8.0 * scale;

            let mut in_line = 0;
            for (i, p) in m.parts.iter().enumerate() {
                if !p.active {
                    continue;
                }

                if p.break_count > 0 {
                    let _ = write!(part_buf, "P{}:怯{}/破{}[{}] ", i + 1, p.stagger_hp, p.break_hp, p.break_count);
                } else if p.break_hp > 0 {
                    let _ = write!(part_buf, "P{}:怯{}/破{} ", i + 1, p.stagger_hp, p.break_hp);
                } else {
                    let _ = write!(part_buf, "P{}:怯{} ", i + 1, p.stagger_hp);
                }

                in_line += 1;
                if in_line >= 4 {
                    draw_outlined_text(
                        &draw_list,
                        ImVec2::new(part_x, part_y),
                        label_color,
                        outline_color,
                        cfg.font_outline,
                        part_font_size,
                        part_buf.as_str(),
                    );
                    part_y += part_font_size + 2.0 * scale;
                    part_buf.clear();
                    in_line = 0;
                }
            }

            if !part_buf.is_empty() {
                draw_outlined_text(
                    &draw_list,
                    ImVec2::new(part_x, part_y),
                    label_color,
                    outline_color,
                    cfg.font_outline,
                    part_font_size,
                    part_buf.as_str(),
                );
                part_y += part_font_size + 2.0 * scale;
            }

            let margin = (row_spacing - bar_height).max(4.0 * scale);
            current_y = part_y + margin;
        } else {
            current_y += row_spacing;
        }
    }
}
