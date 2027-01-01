use eframe::{egui, egui_wgpu, wgpu};
use std::borrow::Cow;
use std::f32::consts::{PI, TAU};
use std::num::NonZeroU64;
use std::path::PathBuf;
use std::time::Instant;

const DURATION_SECS: f32 = 3.35;
// Once the wave clears the buttons, the remaining spark is decorative.
const REVEAL_SECS: f32 = 2.34;
const ORBIT_WGSL: &str = include_str!("orbit.wgsl");

pub struct Orbit {
    target_format: Option<wgpu::TextureFormat>,
    is_server: bool,
    is_preview: bool,
    active: bool,
    started_at: Option<Instant>,
    frozen_secs: Option<f32>,
    skip_next: bool,
}

impl Orbit {
    pub fn new(cc: &eframe::CreationContext<'_>, is_server: bool, is_preview: bool) -> Self {
        let render_state = cc.wgpu_render_state.as_ref();
        let target_format = render_state.map(|s| s.target_format);
        let has_wgpu = render_state.is_some();

        if is_preview {
            let frozen_secs = read_preview_freeze_secs();
            return Self {
                target_format,
                is_server,
                is_preview: true,
                active: has_wgpu && frozen_secs.is_some(),
                started_at: None,
                frozen_secs,
                skip_next: false,
            };
        }

        let skip_next = load_skip_pref(is_server);
        let software = render_state.is_some_and(is_software_mode);
        let reduced_motion = prefers_reduced_motion();
        let active = has_wgpu && !skip_next && !software && !reduced_motion;

        Self {
            target_format,
            is_server,
            is_preview: false,
            active,
            started_at: None,
            frozen_secs: None,
            skip_next,
        }
    }

    pub fn replay_button(&mut self, ui: &mut egui::Ui, rect: egui::Rect, enabled: bool) {
        let badge_d = 30.0_f32;
        let btn_rect = if rect.width() > badge_d * 2.0 && rect.height() > badge_d * 2.0 {
            let center = egui::pos2(
                rect.right() - 14.0 - badge_d * 0.5,
                rect.top() + 12.0 + badge_d * 0.5,
            );
            egui::Rect::from_center_size(center, egui::Vec2::splat(badge_d))
        } else {
            let d = rect.width().min(rect.height()).clamp(18.0, 36.0);
            egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(d))
        };

        let id = egui::Id::new("cobblemon_orbit_replay_btn");
        let response = ui
            .interact(
                btn_rect,
                id,
                if enabled {
                    egui::Sense::click()
                } else {
                    egui::Sense::hover()
                },
            )
            .on_hover_cursor(if enabled {
                egui::CursorIcon::PointingHand
            } else {
                egui::CursorIcon::Default
            })
            .on_hover_text(if enabled {
                "重播開場動畫"
            } else {
                "工作完成後可重播開場動畫"
            });

        let painter = ui.painter();
        let center = btn_rect.center();
        let badge_r = btn_rect.width().min(btn_rect.height()) * 0.5;
        let hovered = response.hovered();
        let pressed = response.is_pointer_button_down_on();

        // Soft drop shadow behind compact dark circle badge
        painter.circle_filled(
            center + egui::vec2(0.0, 1.5),
            badge_r,
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 96),
        );

        let badge_fill = if pressed {
            egui::Color32::from_rgba_unmultiplied(44, 28, 82, 245)
        } else if hovered {
            egui::Color32::from_rgba_unmultiplied(28, 22, 54, 238)
        } else {
            egui::Color32::from_rgba_unmultiplied(15, 16, 30, 212)
        };
        let rim_color = if hovered || pressed {
            egui::Color32::from_rgba_unmultiplied(216, 180, 254, 242)
        } else {
            egui::Color32::from_rgba_unmultiplied(168, 128, 255, 138)
        };

        painter.circle_filled(center, badge_r, badge_fill);
        painter.circle_stroke(center, badge_r - 0.5, egui::Stroke::new(1.1_f32, rim_color));

        if hovered {
            painter.circle_stroke(
                center,
                badge_r + 1.2,
                egui::Stroke::new(
                    1.0_f32,
                    egui::Color32::from_rgba_unmultiplied(192, 132, 252, 95),
                ),
            );
        }

        // Purple-white stylized orbit ball icon
        let ball_r = badge_r * 0.58;
        let dark_band = egui::Color32::from_rgb(24, 18, 42);
        let top_purple = if hovered || pressed {
            egui::Color32::from_rgb(174, 102, 255)
        } else {
            egui::Color32::from_rgb(147, 72, 235)
        };
        let bottom_white = egui::Color32::from_rgb(244, 242, 255);

        painter.add(egui::Shape::convex_polygon(
            semicircle_points(center, ball_r, true, 20),
            top_purple,
            egui::Stroke::NONE,
        ));
        painter.add(egui::Shape::convex_polygon(
            semicircle_points(center, ball_r, false, 20),
            bottom_white,
            egui::Stroke::NONE,
        ));

        // Glossy specular highlight on the upper purple hemisphere
        painter.circle_filled(
            center + egui::vec2(-ball_r * 0.34, -ball_r * 0.40),
            ball_r * 0.24,
            egui::Color32::from_rgba_unmultiplied(248, 244, 255, 150),
        );
        // Subtle lavender reflection on lower white arc
        painter.circle_filled(
            center + egui::vec2(ball_r * 0.24, ball_r * 0.40),
            ball_r * 0.16,
            egui::Color32::from_rgba_unmultiplied(196, 181, 253, 88),
        );

        // Equatorial seam & outer rim
        let seam_w = (ball_r * 0.22).max(1.4);
        painter.line_segment(
            [
                egui::pos2(center.x - ball_r + 0.3, center.y),
                egui::pos2(center.x + ball_r - 0.3, center.y),
            ],
            egui::Stroke::new(seam_w, dark_band),
        );
        painter.circle_stroke(center, ball_r, egui::Stroke::new(1.15_f32, dark_band));

        // Center clasp button
        painter.circle_filled(center, ball_r * 0.34, dark_band);
        painter.circle_filled(
            center,
            ball_r * 0.21,
            egui::Color32::from_rgb(248, 245, 255),
        );
        if hovered || pressed {
            painter.circle_filled(
                center,
                ball_r * 0.10,
                egui::Color32::from_rgb(192, 132, 252),
            );
        }

        if enabled && response.clicked() && self.target_format.is_some() {
            self.active = true;
            self.started_at = None;
            self.frozen_secs = None;
            ui.ctx().request_repaint();
        }
    }

    // Consume keys before a focused action behind the overlay can use them.
    pub fn handle_keys(&mut self, ctx: &egui::Context) {
        let elapsed = self.frozen_secs.unwrap_or_else(|| {
            self.started_at
                .map_or(0.0, |start| start.elapsed().as_secs_f32())
        });
        if self.active
            && elapsed < REVEAL_SECS
            && ctx.input_mut(|i| {
                [egui::Key::Escape, egui::Key::Space, egui::Key::Enter]
                    .into_iter()
                    .any(|key| i.consume_key(egui::Modifiers::NONE, key))
            })
        {
            self.dismiss();
            ctx.request_repaint();
        }
    }

    pub fn paint(&mut self, ctx: &egui::Context, cancel: bool) {
        if !self.active {
            return;
        }

        if cancel {
            self.dismiss();
            ctx.request_repaint();
            return;
        }

        let Some(target_format) = self.target_format else {
            return;
        };

        let time_secs = if let Some(frozen) = self.frozen_secs {
            frozen
        } else {
            let started = *self.started_at.get_or_insert_with(Instant::now);
            let elapsed = started.elapsed().as_secs_f32();
            if elapsed >= DURATION_SECS {
                self.dismiss();
                ctx.request_repaint();
                return;
            }
            elapsed
        };

        let viewport_rect = ctx.viewport_rect();
        if viewport_rect.width() <= 0.0 || viewport_rect.height() <= 0.0 {
            if self.frozen_secs.is_none() {
                ctx.request_repaint();
            }
            return;
        }

        let blocker_layer = egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("cobblemon_orbit_blocker"),
        );
        let controls_layer = egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("cobblemon_orbit_controls"),
        );

        if time_secs < REVEAL_SECS {
            ctx.memory_mut(|mem| mem.set_modal_layer(blocker_layer));

            // Full-screen pointer blocker on foreground order (raw keyboard and drag-and-drop stay intact).
            egui::Area::new(blocker_layer.id)
                .order(egui::Order::Foreground)
                .fixed_pos(viewport_rect.min)
                .default_size(viewport_rect.size())
                .constrain(false)
                .fade_in(false)
                .interactable(true)
                .sense(egui::Sense::click_and_drag())
                .show(ctx, |ui| {
                    ui.set_clip_rect(viewport_rect);
                    let _ =
                        ui.allocate_exact_size(viewport_rect.size(), egui::Sense::click_and_drag());
                });
        }

        // Paint shader callback directly onto the blocker layer so frame 1 is visible
        // (bypassing Area's initial sizing-pass opacity) and always ordered beneath controls.
        let callback = egui_wgpu::Callback::new_paint_callback(
            viewport_rect,
            OrbitCallback {
                target_format,
                time_secs,
                is_server: self.is_server,
            },
        );
        egui::Painter::new(ctx.clone(), blocker_layer, viewport_rect).add(callback);

        if time_secs >= REVEAL_SECS {
            if self.frozen_secs.is_none() {
                ctx.request_repaint();
            }
            return;
        }

        let border_color = if self.is_server {
            egui::Color32::from_rgba_unmultiplied(72, 198, 162, 118)
        } else {
            egui::Color32::from_rgba_unmultiplied(168, 128, 255, 118)
        };
        let hover_stroke = if self.is_server {
            egui::Color32::from_rgb(110, 231, 183)
        } else {
            egui::Color32::from_rgb(216, 180, 254)
        };

        let mut skip_clicked = false;
        let mut skip_pref_changed = false;

        egui::Area::new(controls_layer.id)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::Vec2::new(-16.0, -14.0))
            .default_size(egui::Vec2::new(190.0, 34.0))
            .constrain_to(viewport_rect)
            .fade_in(false)
            .interactable(true)
            .show(ctx, |ui| {
                ui.multiply_opacity(((REVEAL_SECS - time_secs) / 0.23).clamp(0.0, 1.0));
                egui::Frame::NONE
                    .fill(egui::Color32::from_rgba_unmultiplied(13, 15, 28, 214))
                    .stroke(egui::Stroke::new(1.0_f32, border_color))
                    .corner_radius(egui::CornerRadius::same(16))
                    .inner_margin(egui::Margin::symmetric(12, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let cb = ui.checkbox(
                                &mut self.skip_next,
                                egui::RichText::new("下次略過")
                                    .size(12.0)
                                    .color(egui::Color32::from_rgb(224, 228, 242)),
                            );
                            if cb.changed() {
                                skip_pref_changed = true;
                            }

                            let skip_btn = egui::Button::new(
                                egui::RichText::new("略過")
                                    .size(12.0)
                                    .strong()
                                    .color(egui::Color32::from_rgb(245, 246, 252)),
                            )
                            .fill(egui::Color32::from_rgba_unmultiplied(44, 48, 76, 228))
                            .stroke(egui::Stroke::new(1.0_f32, border_color))
                            .corner_radius(egui::CornerRadius::same(11))
                            .min_size(egui::Vec2::new(48.0, 22.0));

                            let resp = ui
                                .add(skip_btn)
                                .on_hover_text("略過開場動畫 (Esc / Enter / Space)");
                            if resp.hovered() {
                                ui.painter().rect_stroke(
                                    resp.rect,
                                    egui::CornerRadius::same(11),
                                    egui::Stroke::new(1.0_f32, hover_stroke),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            if resp.clicked() {
                                skip_clicked = true;
                            }
                        });
                    });
            });

        // Guarantee controls stay above the fullscreen shader even after clicks on the blocker.
        ctx.move_to_top(blocker_layer);
        ctx.move_to_top(controls_layer);

        if skip_pref_changed && !self.is_preview {
            save_skip_pref(self.is_server, self.skip_next);
        }

        if skip_clicked {
            self.dismiss();
            ctx.request_repaint();
            return;
        }

        if self.frozen_secs.is_none() {
            ctx.request_repaint();
        }
    }

    fn dismiss(&mut self) {
        self.active = false;
        self.started_at = None;
        self.frozen_secs = None;
    }
}

struct OrbitCallback {
    target_format: wgpu::TextureFormat,
    time_secs: f32,
    is_server: bool,
}

struct OrbitResources {
    target_format: wgpu::TextureFormat,
    uniform_buffer: wgpu::Buffer,
    uniform_bind_group: wgpu::BindGroup,
    orbit_pipeline: wgpu::RenderPipeline,
}

impl OrbitResources {
    fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cobblemon_orbit_shader"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(ORBIT_WGSL)),
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cobblemon_orbit_uniform"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let uniform_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cobblemon_orbit_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(16),
                },
                count: None,
            }],
        });

        let uniform_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cobblemon_orbit_bg"),
            layout: &uniform_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });

        let orbit_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cobblemon_orbit_pipeline_layout"),
            bind_group_layouts: &[&uniform_bgl],
            push_constant_ranges: &[],
        });

        let is_srgb = target_format.is_srgb();
        let orbit_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cobblemon_orbit_pipeline"),
            layout: Some(&orbit_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(if is_srgb { "fs_srgb" } else { "fs_main" }),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });

        Self {
            target_format,
            uniform_buffer,
            uniform_bind_group,
            orbit_pipeline,
        }
    }
}

impl egui_wgpu::CallbackTrait for OrbitCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen_descriptor: &egui_wgpu::ScreenDescriptor,
        _egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let [w, h] = screen_descriptor.size_in_pixels;
        if w == 0 || h == 0 {
            return Vec::new();
        }

        let needs_init = match callback_resources.get::<OrbitResources>() {
            Some(res) => res.target_format != self.target_format,
            None => true,
        };
        if needs_init {
            callback_resources.insert(OrbitResources::new(device, self.target_format));
        }

        let Some(res) = callback_resources.get_mut::<OrbitResources>() else {
            return Vec::new();
        };

        let params: [f32; 4] = [
            w as f32,
            h as f32,
            self.time_secs,
            // Pack the variant in the sign of the scale to keep this a vec4.
            if self.is_server {
                screen_descriptor.pixels_per_point
            } else {
                -screen_descriptor.pixels_per_point
            },
        ];
        let mut bytes = [0u8; 16];
        for (i, v) in params.iter().enumerate() {
            bytes[i * 4..(i + 1) * 4].copy_from_slice(&v.to_ne_bytes());
        }
        queue.write_buffer(&res.uniform_buffer, 0, &bytes);

        Vec::new()
    }

    fn paint(
        &self,
        info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &egui_wgpu::CallbackResources,
    ) {
        let [w, h] = info.screen_size_px;
        if w == 0 || h == 0 {
            return;
        }
        let Some(res) = callback_resources.get::<OrbitResources>() else {
            return;
        };

        render_pass.set_viewport(0.0, 0.0, w as f32, h as f32, 0.0, 1.0);
        render_pass.set_scissor_rect(0, 0, w, h);

        render_pass.set_pipeline(&res.orbit_pipeline);
        render_pass.set_bind_group(0, &res.uniform_bind_group, &[]);
        render_pass.draw(0..3, 0..1);
    }
}

fn semicircle_points(
    center: egui::Pos2,
    radius: f32,
    top: bool,
    segments: usize,
) -> Vec<egui::Pos2> {
    let start = if top { PI } else { 0.0 };
    let end = if top { TAU } else { PI };
    let mut pts = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let t = i as f32 / segments as f32;
        let a = start + (end - start) * t;
        pts.push(egui::pos2(
            center.x + radius * a.cos(),
            center.y + radius * a.sin(),
        ));
    }
    pts
}

fn read_preview_freeze_secs() -> Option<f32> {
    let raw = std::env::var("COBBLEMON_ORBIT_MS").ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let ms: f32 = trimmed.parse().ok()?;
    if !ms.is_finite() || ms < 0.0 {
        return None;
    }
    Some((ms / 1000.0).clamp(0.0, DURATION_SECS))
}

fn is_software_mode(render_state: &egui_wgpu::RenderState) -> bool {
    let env_soft = std::env::var("COBBLEMON_SOFTWARE")
        .map(|v| {
            let t = v.trim();
            t == "1" || t.eq_ignore_ascii_case("true") || t.eq_ignore_ascii_case("yes")
        })
        .unwrap_or(false);
    let arg_soft = std::env::args().any(|a| a == "--software");
    let cpu_adapter = render_state.adapter.get_info().device_type == wgpu::DeviceType::Cpu;
    env_soft || arg_soft || cpu_adapter
}

fn prefs_path(is_server: bool) -> Option<PathBuf> {
    let app_dir = if is_server {
        "CobblemonServerUpdater"
    } else {
        "CobblemonAutoUpdater"
    };

    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os("APPDATA").filter(|v| !v.is_empty()))
        .map(PathBuf::from)?;

    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|h| PathBuf::from(h).join(".config"))
        })?;

    Some(base.join(app_dir).join("orbit.json"))
}

fn load_skip_pref(is_server: bool) -> bool {
    let Some(path) = prefs_path(is_server) else {
        return false;
    };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return false;
    };
    serde_json::from_str::<serde_json::Value>(&raw)
        .ok()
        .and_then(|v| v.get("skip_intro")?.as_bool())
        .unwrap_or(false)
}

fn save_skip_pref(is_server: bool, skip_intro: bool) {
    let Some(path) = prefs_path(is_server) else {
        return;
    };
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return;
        }
    }
    let body = if skip_intro {
        "{\n  \"skip_intro\": true\n}\n"
    } else {
        "{\n  \"skip_intro\": false\n}\n"
    };
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    if std::fs::write(&tmp, body).is_ok() {
        if std::fs::rename(&tmp, &path).is_err() {
            let _ = std::fs::remove_file(&tmp);
            let _ = std::fs::write(&path, body);
        }
    }
}

#[cfg(windows)]
pub(crate) fn prefers_reduced_motion() -> bool {
    const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;

    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(
            ui_action: u32,
            ui_param: u32,
            pv_param: *mut std::ffi::c_void,
            f_win_ini: u32,
        ) -> i32;
    }

    let mut animations_enabled: i32 = 1;
    // SAFETY: `animations_enabled` is a valid aligned `i32` matching Win32 `BOOL`;
    // `SPI_GETCLIENTAREAANIMATION` writes a single `BOOL` to `pv_param`.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut animations_enabled as *mut i32).cast(),
            0,
        )
    };
    ok != 0 && animations_enabled == 0
}

#[cfg(not(windows))]
pub(crate) fn prefers_reduced_motion() -> bool {
    false
}
