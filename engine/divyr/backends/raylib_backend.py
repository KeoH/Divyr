"""Unified Raylib (`pyray`) GPU backend for 2D, 2.5D, 3D, declarative UI, input, and audio."""

from __future__ import annotations

import math
from pathlib import Path
from typing import TYPE_CHECKING, Any

import pyray as rl

from ..math3d import Vec3, euler_deg_to_axis_angle
from ..process import FLAG_FLIP_H, FLAG_FLIP_V, Process
from .base import Rect, SoundHandle, Surface, bundled_font_path, bundled_shader_path

if TYPE_CHECKING:
    from ..collision3d import CollisionSystem3D
    from ..models import Mesh, Model, Shader
    from ..process3d import Process3D
    from ..renderer import InputState, TransformCache
    from ..scene3d import Camera3D, Scene3D
    from ..scroll import ScrollManager
    from ..text import TextManager
    from ..ui.manager import UIManager

RL_QUADS = 0x0007


def _rl_color(rgb_or_rgba: tuple[int, ...], alpha_override: int | None = None) -> Any:
    r = max(0, min(255, int(rgb_or_rgba[0])))
    g = max(0, min(255, int(rgb_or_rgba[1])))
    b = max(0, min(255, int(rgb_or_rgba[2])))
    if alpha_override is not None:
        a = max(0, min(255, int(alpha_override)))
    elif len(rgb_or_rgba) >= 4:
        a = max(0, min(255, int(rgb_or_rgba[3])))
    else:
        a = 255
    return rl.Color(r, g, b, a)


class RaylibBackend:
    """GPU-accelerated Raylib backend supporting 2D, 2.5D (alpha-cutout quads/billboards + blob shadows),
    3D meshes/models/lights/fog/shaders, `.dui` overlays, and Raylib audio/input.
    """

    name: str = "raylib"

    def __init__(
        self,
        width: int = 320,
        height: int = 240,
        scale: int = 2,
        title: str = "Divyr",
        smooth_scale: bool = False,
        msaa: bool = False,
        vsync: bool = True,
    ) -> None:
        self.logical_width = max(1, int(width))
        self.logical_height = max(1, int(height))
        self.scale = max(1, int(scale))
        self.title = str(title)
        self.smooth_scale = bool(smooth_scale)
        self.msaa = bool(msaa)
        self.vsync = bool(vsync)

        self.canvas: Surface | None = None
        self.window: Surface | None = None
        self.last_draw_calls: int = 0
        self.last_triangles: int = 0

        self._initialized = False
        self._audio_initialized = False
        self._cursor_locked = False
        self._text_input_enabled = False

        self._render_target: Any = None
        self._post_target_a: Any = None
        self._post_target_b: Any = None
        self._textures: dict[int, tuple[int, Any]] = {}  # id(Surface) -> (version, Texture2D)
        self._fonts: dict[tuple[str, int], Any] = {}
        self._alpha_cutout_shader: Any = None
        self._lighting_shader: Any = None
        self._lighting_locs: dict[str, int] = {}
        self._hit_flash_shader: Any = None
        self._palette_swap_shader: Any = None
        self._lightmap_2d_shader: Any = None
        self._post_shaders: dict[str, Any] = {}
        self._music_stream: Any = None
        self._music_looping: bool = False
        self._music_stems: dict[str, Any] = {}
        self._prev_stick_dirs: set[str] = set()
        self._owned_models: list[Any] = []
        self._owned_shaders: list[Any] = []
        self._owned_sounds: list[Any] = []

    def init(self) -> None:
        if self._initialized:
            return
        rl.set_trace_log_level(rl.TraceLogLevel.LOG_WARNING)

        flags = int(rl.ConfigFlags.FLAG_WINDOW_RESIZABLE)
        if self.vsync:
            flags |= int(rl.ConfigFlags.FLAG_VSYNC_HINT)
        if self.msaa:
            flags |= int(rl.ConfigFlags.FLAG_MSAA_4X_HINT)
        rl.set_config_flags(flags)

        win_w = self.logical_width * self.scale
        win_h = self.logical_height * self.scale
        rl.init_window(win_w, win_h, self.title)
        rl.set_exit_key(0)  # Let Divyr apps handle ESC themselves!

        self._render_target = rl.load_render_texture(self.logical_width, self.logical_height)
        self._post_target_a = rl.load_render_texture(self.logical_width, self.logical_height)
        self._post_target_b = rl.load_render_texture(self.logical_width, self.logical_height)
        tex_filter = (
            rl.TextureFilter.TEXTURE_FILTER_BILINEAR
            if self.smooth_scale
            else rl.TextureFilter.TEXTURE_FILTER_POINT
        )
        rl.set_texture_filter(self._render_target.texture, tex_filter)
        rl.set_texture_filter(self._post_target_a.texture, tex_filter)
        rl.set_texture_filter(self._post_target_b.texture, tex_filter)

        # Load built-in 2.5D/3D GLSL shaders
        cutout_path = bundled_shader_path("alpha_cutout.fs")
        if cutout_path.is_file():
            self._alpha_cutout_shader = rl.load_shader("", str(cutout_path))
            if self._alpha_cutout_shader and self._alpha_cutout_shader.id > 0:
                loc = rl.get_shader_location(self._alpha_cutout_shader, "alphaCutoff")
                if loc >= 0:
                    val = rl.ffi.new("float *", 0.1)
                    rl.set_shader_value(
                        self._alpha_cutout_shader,
                        loc,
                        val,
                        rl.ShaderUniformDataType.SHADER_UNIFORM_FLOAT,
                    )

        vs_path = bundled_shader_path("lighting.vs")
        fs_path = bundled_shader_path("lighting.fs")
        if vs_path.is_file() and fs_path.is_file():
            self._lighting_shader = rl.load_shader(str(vs_path), str(fs_path))
            if self._lighting_shader and self._lighting_shader.id > 0:
                for uname in (
                    "viewPos",
                    "ambientColor",
                    "lightCount",
                    "lightType",
                    "lightPos",
                    "lightDir",
                    "lightColor",
                    "lightIntensity",
                    "fogEnabled",
                    "fogColor",
                    "fogStart",
                    "fogEnd",
                    "fogDensity",
                ):
                    self._lighting_locs[uname] = rl.get_shader_location(self._lighting_shader, uname)

        # Initialize Raylib audio device
        try:
            rl.init_audio_device()
            self._audio_initialized = bool(rl.is_audio_device_ready())
        except Exception:
            self._audio_initialized = False

        self._initialized = True

    def shutdown(self) -> None:
        if not self._initialized:
            return
        try:
            self.stop_music()
            self.stop_music_stems()
            for snd in self._owned_sounds:
                try:
                    rl.unload_sound(snd)
                except Exception:
                    pass
            self._owned_sounds.clear()

            if self._audio_initialized:
                try:
                    rl.close_audio_device()
                except Exception:
                    pass
                self._audio_initialized = False

            for _ver, tex in self._textures.values():
                try:
                    rl.unload_texture(tex)
                except Exception:
                    pass
            self._textures.clear()

            for font in self._fonts.values():
                try:
                    rl.unload_font(font)
                except Exception:
                    pass
            self._fonts.clear()

            for mdl in self._owned_models:
                try:
                    rl.unload_model(mdl)
                except Exception:
                    pass
            self._owned_models.clear()

            for shd in self._owned_shaders:
                try:
                    rl.unload_shader(shd)
                except Exception:
                    pass
            self._owned_shaders.clear()

            if self._alpha_cutout_shader is not None:
                rl.unload_shader(self._alpha_cutout_shader)
                self._alpha_cutout_shader = None
            if self._lighting_shader is not None:
                rl.unload_shader(self._lighting_shader)
                self._lighting_shader = None
            if self._hit_flash_shader is not None:
                rl.unload_shader(self._hit_flash_shader)
                self._hit_flash_shader = None
            if self._palette_swap_shader is not None:
                rl.unload_shader(self._palette_swap_shader)
                self._palette_swap_shader = None
            if self._lightmap_2d_shader is not None:
                rl.unload_shader(self._lightmap_2d_shader)
                self._lightmap_2d_shader = None
            for pshd in self._post_shaders.values():
                try:
                    rl.unload_shader(pshd)
                except Exception:
                    pass
            self._post_shaders.clear()

            for rt_attr in ("_render_target", "_post_target_a", "_post_target_b"):
                rt_obj = getattr(self, rt_attr, None)
                if rt_obj is not None:
                    rl.unload_render_texture(rt_obj)
                    setattr(self, rt_attr, None)

            rl.close_window()
        finally:
            self._initialized = False

    def window_size(self) -> tuple[int, int]:
        if self._initialized:
            return (max(1, int(rl.get_screen_width())), max(1, int(rl.get_screen_height())))
        return (self.logical_width * self.scale, self.logical_height * self.scale)

    def set_cursor_locked(self, locked: bool) -> None:
        want = bool(locked)
        if want == self._cursor_locked:
            return
        self._cursor_locked = want
        if self._initialized:
            if want:
                rl.disable_cursor()
            else:
                rl.enable_cursor()

    def set_text_input_enabled(self, enabled: bool) -> None:
        self._text_input_enabled = bool(enabled)

    # ---- Input Polling ----

    def poll_input(self, input_state: InputState, logical_size: tuple[int, int]) -> None:
        from ..renderer import ALL_TRACKED_KEY_CODES

        if not self._initialized:
            input_state.begin_frame(None, self.window_size(), logical_size)
            return

        held: set[int] = set()
        pressed: set[int] = set()
        released: set[int] = set()
        for code in ALL_TRACKED_KEY_CODES:
            if rl.is_key_down(code):
                held.add(code)
            if rl.is_key_pressed(code):
                pressed.add(code)
            if rl.is_key_released(code):
                released.add(code)

        # Drain UTF-8 character queue (for `<input>` widgets)
        chars: list[str] = []
        ch = rl.get_char_pressed()
        while ch > 0:
            chars.append(chr(ch))
            ch = rl.get_char_pressed()
        text_in = "".join(chars)

        mpos = rl.get_mouse_position()
        mdelta = rl.get_mouse_delta()
        mwheel = rl.get_mouse_wheel_move_v()

        mb_left = rl.MouseButton.MOUSE_BUTTON_LEFT
        mb_mid = rl.MouseButton.MOUSE_BUTTON_MIDDLE
        mb_right = rl.MouseButton.MOUSE_BUTTON_RIGHT
        # Divyr convention: (left, middle, right)
        m_btns = (
            bool(rl.is_mouse_button_down(mb_left)),
            bool(rl.is_mouse_button_down(mb_mid)),
            bool(rl.is_mouse_button_down(mb_right)),
        )
        m_pressed = (
            bool(rl.is_mouse_button_pressed(mb_left)),
            bool(rl.is_mouse_button_pressed(mb_mid)),
            bool(rl.is_mouse_button_pressed(mb_right)),
        )
        m_released: set[int] = set()
        if rl.is_mouse_button_released(mb_left):
            m_released.add(0)
        if rl.is_mouse_button_released(mb_mid):
            m_released.add(1)
        if rl.is_mouse_button_released(mb_right):
            m_released.add(2)

        # Gamepad polling
        gp_pressed: set[str] = set()
        axes_map: dict[tuple[int, int], float] = {}
        btns_map: dict[tuple[int, int], bool] = {}
        cur_stick_dirs: set[str] = set()

        for gp_id in range(4):
            if not rl.is_gamepad_available(gp_id):
                continue
            for ax in range(6):
                axes_map[(gp_id, ax)] = float(rl.get_gamepad_axis_movement(gp_id, ax))
            for btn in range(18):
                btns_map[(gp_id, btn)] = bool(rl.is_gamepad_button_down(gp_id, btn))

            if rl.is_gamepad_button_pressed(gp_id, rl.GamepadButton.GAMEPAD_BUTTON_LEFT_FACE_UP):
                gp_pressed.add("up")
            if rl.is_gamepad_button_pressed(gp_id, rl.GamepadButton.GAMEPAD_BUTTON_LEFT_FACE_DOWN):
                gp_pressed.add("down")
            if rl.is_gamepad_button_pressed(gp_id, rl.GamepadButton.GAMEPAD_BUTTON_LEFT_FACE_LEFT):
                gp_pressed.add("left")
            if rl.is_gamepad_button_pressed(gp_id, rl.GamepadButton.GAMEPAD_BUTTON_LEFT_FACE_RIGHT):
                gp_pressed.add("right")
            if rl.is_gamepad_button_pressed(gp_id, rl.GamepadButton.GAMEPAD_BUTTON_RIGHT_FACE_DOWN):
                gp_pressed.add("confirm")
            if rl.is_gamepad_button_pressed(gp_id, rl.GamepadButton.GAMEPAD_BUTTON_RIGHT_FACE_RIGHT):
                gp_pressed.add("cancel")

            ax_x = axes_map.get((gp_id, 0), 0.0)
            ax_y = axes_map.get((gp_id, 1), 0.0)
            if ax_x < -0.55:
                cur_stick_dirs.add("left")
            elif ax_x > 0.55:
                cur_stick_dirs.add("right")
            if ax_y < -0.55:
                cur_stick_dirs.add("up")
            elif ax_y > 0.55:
                cur_stick_dirs.add("down")

        if cur_stick_dirs:
            gp_pressed.update(cur_stick_dirs - self._prev_stick_dirs)
        self._prev_stick_dirs = cur_stick_dirs
        input_state.set_gamepad_state(axes=axes_map, buttons=btns_map)

        resized = self.window_size() if rl.is_window_resized() else None
        input_state.cursor_locked = self._cursor_locked
        input_state.begin_frame(
            events=None,
            window_size=self.window_size(),
            logical_size=logical_size,
            polled_held=held,
            polled_pressed=pressed,
            polled_released=released,
            polled_mouse_pos=(mpos.x, mpos.y),
            polled_mouse_delta=(mdelta.x, mdelta.y),
            polled_mouse_buttons=m_btns,
            polled_mouse_pressed=m_pressed,
            polled_mouse_released=m_released,
            polled_mouse_wheel=(mwheel.x, mwheel.y),
            polled_text=text_in,
            polled_gamepad_pressed=gp_pressed,
            polled_quit=bool(rl.window_should_close()),
            polled_resized=resized,
        )

    # ---- GPU Resource Upload / Caching ----

    def _upload_surface_texture(self, surface: Surface, *, smooth: bool = False) -> Any:
        sid = id(surface)
        cached = self._textures.get(sid)
        if cached is not None and cached[0] == surface._version:
            return cached[1]
        if cached is not None:
            try:
                rl.unload_texture(cached[1])
            except Exception:
                pass

        rgba = surface.image if surface.image.mode == "RGBA" else surface.image.convert("RGBA")
        raw_bytes = rgba.tobytes()
        buf = rl.ffi.from_buffer("unsigned char[]", raw_bytes)
        img = rl.Image(
            buf,
            rgba.width,
            rgba.height,
            1,
            int(rl.PixelFormat.PIXELFORMAT_UNCOMPRESSED_R8G8B8A8),
        )
        tex = rl.load_texture_from_image(img)
        rl.set_texture_filter(
            tex,
            rl.TextureFilter.TEXTURE_FILTER_BILINEAR
            if smooth
            else rl.TextureFilter.TEXTURE_FILTER_POINT,
        )
        self._textures[sid] = (surface._version, tex)
        return tex

    def _get_rl_font(self, font_path: str | None, size: int) -> Any:
        sz = max(6, int(size))
        path_str = ""
        if font_path and Path(font_path).is_file():
            path_str = str(font_path)
        else:
            bundled = bundled_font_path("DejaVuSans.ttf")
            if bundled.is_file():
                path_str = str(bundled)

        key = (path_str, sz)
        cached = self._fonts.get(key)
        if cached is not None:
            return cached

        if path_str:
            font = rl.load_font_ex(path_str, sz, None, 256)
            rl.set_texture_filter(font.texture, rl.TextureFilter.TEXTURE_FILTER_BILINEAR)
        else:
            font = rl.get_font_default()
        self._fonts[key] = font
        return font

    def _ensure_gpu_model(self, model: Model | None, mesh: Mesh | None) -> Any:
        backend_id = id(self)
        if model is not None:
            if model._gpu_model is not None and model._gpu_backend_id == backend_id:
                return model._gpu_model
            rl_mdl = None
            if model.path is not None and model.path.is_file():
                rl_mdl = rl.load_model(str(model.path))
            elif model.mesh is not None:
                rl_mdl = self._build_procedural_model(model.mesh)
            if rl_mdl is not None:
                if self._lighting_shader is not None and self._lighting_shader.id > 0:
                    for i in range(rl_mdl.materialCount):
                        rl_mdl.materials[i].shader = self._lighting_shader
                model._gpu_model = rl_mdl
                model._gpu_backend_id = backend_id
                self._owned_models.append(rl_mdl)
            return rl_mdl

        if mesh is not None:
            if mesh._gpu_mesh is not None:
                return mesh._gpu_mesh
            rl_mdl = self._build_procedural_model(mesh)
            if rl_mdl is not None:
                if self._lighting_shader is not None and self._lighting_shader.id > 0:
                    for i in range(rl_mdl.materialCount):
                        rl_mdl.materials[i].shader = self._lighting_shader
                mesh._gpu_mesh = rl_mdl
                self._owned_models.append(rl_mdl)
            return rl_mdl
        return None

    def _build_procedural_model(self, mesh: Mesh) -> Any:
        p = mesh.params
        if mesh.kind == "cube":
            rl_mesh = rl.gen_mesh_cube(
                float(p.get("width", 1.0)),
                float(p.get("height", 1.0)),
                float(p.get("length", 1.0)),
            )
        elif mesh.kind == "plane":
            rl_mesh = rl.gen_mesh_plane(
                float(p.get("width", 10.0)),
                float(p.get("length", 10.0)),
                int(p.get("res_x", 1)),
                int(p.get("res_z", 1)),
            )
        elif mesh.kind == "sphere":
            rl_mesh = rl.gen_mesh_sphere(
                float(p.get("radius", 0.5)),
                int(p.get("rings", 16)),
                int(p.get("slices", 16)),
            )
        elif mesh.kind == "cylinder":
            rl_mesh = rl.gen_mesh_cylinder(
                float(p.get("radius", 0.5)),
                float(p.get("height", 1.0)),
                int(p.get("slices", 16)),
            )
        else:
            rl_mesh = rl.gen_mesh_cube(1.0, 1.0, 1.0)
        return rl.load_model_from_mesh(rl_mesh)

    def _ensure_gpu_shader(self, shader: Shader) -> Any:
        backend_id = id(self)
        if shader._gpu_shader is not None and shader._gpu_backend_id == backend_id and not shader._needs_reload:
            return shader._gpu_shader
        if shader._gpu_shader is not None:
            try:
                rl.unload_shader(shader._gpu_shader)
            except Exception:
                pass
            shader._gpu_shader = None

        vs_str = str(shader.vs_path) if shader.vs_path is not None else ""
        fs_str = str(shader.fs_path) if shader.fs_path is not None else ""
        rl_shd = rl.load_shader(vs_str, fs_str)
        shader._gpu_shader = rl_shd
        shader._gpu_backend_id = backend_id
        shader._needs_reload = False
        self._owned_shaders.append(rl_shd)
        return rl_shd

    def _upload_lighting_uniforms(self, scene_3d: Scene3D, cam: Camera3D) -> None:
        if self._lighting_shader is None or self._lighting_shader.id <= 0:
            return
        shd = self._lighting_shader
        locs = self._lighting_locs

        def _set_vec3(name: str, v: Vec3) -> None:
            loc = locs.get(name, -1)
            if loc >= 0:
                arr = rl.ffi.new("float[3]", [float(v.x), float(v.y), float(v.z)])
                rl.set_shader_value(shd, loc, arr, rl.ShaderUniformDataType.SHADER_UNIFORM_VEC3)

        def _set_vec4(name: str, vals: tuple[float, float, float, float]) -> None:
            loc = locs.get(name, -1)
            if loc >= 0:
                arr = rl.ffi.new("float[4]", [float(vals[0]), float(vals[1]), float(vals[2]), float(vals[3])])
                rl.set_shader_value(shd, loc, arr, rl.ShaderUniformDataType.SHADER_UNIFORM_VEC4)

        def _set_int(name: str, v: int) -> None:
            loc = locs.get(name, -1)
            if loc >= 0:
                arr = rl.ffi.new("int *", int(v))
                rl.set_shader_value(shd, loc, arr, rl.ShaderUniformDataType.SHADER_UNIFORM_INT)

        def _set_float(name: str, v: float) -> None:
            loc = locs.get(name, -1)
            if loc >= 0:
                arr = rl.ffi.new("float *", float(v))
                rl.set_shader_value(shd, loc, arr, rl.ShaderUniformDataType.SHADER_UNIFORM_FLOAT)

        _set_vec3("viewPos", cam.position)

        # Ambient contribution
        amb_r, amb_g, amb_b = scene_3d.ambient_color
        amb_int = 1.0
        active_lights = []
        for lt in scene_3d.lights:
            if not lt.enabled:
                continue
            if lt.kind == "ambient":
                amb_r, amb_g, amb_b = lt.color
                amb_int = lt.intensity
            else:
                active_lights.append(lt)

        _set_vec4("ambientColor", (amb_r / 255.0, amb_g / 255.0, amb_b / 255.0, amb_int))

        max_l = min(4, len(active_lights))
        _set_int("lightCount", max_l)
        for i in range(max_l):
            lt = active_lights[i]
            ltype = 0 if lt.kind == "directional" else 1
            loc_t = rl.get_shader_location(shd, f"lightType[{i}]")
            if loc_t >= 0:
                rl.set_shader_value(shd, loc_t, rl.ffi.new("int *", ltype), rl.ShaderUniformDataType.SHADER_UNIFORM_INT)
            loc_p = rl.get_shader_location(shd, f"lightPos[{i}]")
            if loc_p >= 0:
                rl.set_shader_value(
                    shd,
                    loc_p,
                    rl.ffi.new("float[3]", [lt.position.x, lt.position.y, lt.position.z]),
                    rl.ShaderUniformDataType.SHADER_UNIFORM_VEC3,
                )
            loc_d = rl.get_shader_location(shd, f"lightDir[{i}]")
            if loc_d >= 0:
                rl.set_shader_value(
                    shd,
                    loc_d,
                    rl.ffi.new("float[3]", [lt.direction.x, lt.direction.y, lt.direction.z]),
                    rl.ShaderUniformDataType.SHADER_UNIFORM_VEC3,
                )
            loc_c = rl.get_shader_location(shd, f"lightColor[{i}]")
            if loc_c >= 0:
                rl.set_shader_value(
                    shd,
                    loc_c,
                    rl.ffi.new("float[4]", [lt.color[0] / 255.0, lt.color[1] / 255.0, lt.color[2] / 255.0, 1.0]),
                    rl.ShaderUniformDataType.SHADER_UNIFORM_VEC4,
                )
            loc_i = rl.get_shader_location(shd, f"lightIntensity[{i}]")
            if loc_i >= 0:
                rl.set_shader_value(
                    shd,
                    loc_i,
                    rl.ffi.new("float *", float(lt.intensity)),
                    rl.ShaderUniformDataType.SHADER_UNIFORM_FLOAT,
                )

        fog = scene_3d.fog
        if fog is not None and fog.enabled:
            _set_int("fogEnabled", 1)
            _set_vec4("fogColor", (fog.color[0] / 255.0, fog.color[1] / 255.0, fog.color[2] / 255.0, 1.0))
            _set_float("fogStart", fog.start)
            _set_float("fogEnd", fog.end)
            _set_float("fogDensity", fog.density)
        else:
            _set_int("fogEnabled", 0)

    def _draw_upright_quad_3d(
        self,
        tex: Any,
        proc: Process3D,
        width_units: float,
        height_units: float,
    ) -> None:
        """Render a double-sided upright 2.5D textured quad in 3D space rotated by `proc.ry`."""
        hw = width_units * 0.5 * abs(proc.scale_x)
        hh = height_units * 0.5 * abs(proc.scale_y)
        u0, u1 = (1.0, 0.0) if (proc.flags & FLAG_FLIP_H) else (0.0, 1.0)
        v0, v1 = (1.0, 0.0) if (proc.flags & FLAG_FLIP_V) else (0.0, 1.0)

        yaw = math.radians(proc.ry)
        cos_y = math.cos(yaw)
        sin_y = math.sin(yaw)

        # Right axis along local X rotated by yaw
        rx, rz = cos_y * hw, -sin_y * hw
        px, py, pz = proc.x, proc.y, proc.z
        col = _rl_color(proc.color, alpha_override=proc.alpha)

        rl.rl_set_texture(tex.id)
        rl.rl_begin(RL_QUADS)
        rl.rl_color4ub(col.r, col.g, col.b, col.a)
        rl.rl_normal3f(sin_y, 0.0, cos_y)

        # Front face
        rl.rl_tex_coord2f(u0, v1)
        rl.rl_vertex3f(px - rx, py - hh, pz - rz)
        rl.rl_tex_coord2f(u1, v1)
        rl.rl_vertex3f(px + rx, py - hh, pz + rz)
        rl.rl_tex_coord2f(u1, v0)
        rl.rl_vertex3f(px + rx, py + hh, pz + rz)
        rl.rl_tex_coord2f(u0, v0)
        rl.rl_vertex3f(px - rx, py + hh, pz - rz)

        # Back face (double-sided for Paper Mario / 2.5D turns)
        rl.rl_normal3f(-sin_y, 0.0, -cos_y)
        rl.rl_tex_coord2f(u1, v1)
        rl.rl_vertex3f(px + rx, py - hh, pz + rz)
        rl.rl_tex_coord2f(u0, v1)
        rl.rl_vertex3f(px - rx, py - hh, pz - rz)
        rl.rl_tex_coord2f(u0, v0)
        rl.rl_vertex3f(px - rx, py + hh, pz - rz)
        rl.rl_tex_coord2f(u1, v0)
        rl.rl_vertex3f(px + rx, py + hh, pz + rz)

        rl.rl_end()
        rl.rl_set_texture(0)

    def _get_builtin_fs_shader(self, attr_name: str, filename: str) -> Any:
        shd = getattr(self, attr_name, None)
        if shd is not None:
            return shd
        p = bundled_shader_path(filename)
        if p.is_file():
            shd = rl.load_shader("", str(p))
            setattr(self, attr_name, shd)
            return shd
        return None

    def _get_post_shader(self, effect_name: str) -> Any:
        from ..vfx import POST_EFFECT_SHADERS

        cached = self._post_shaders.get(effect_name)
        if cached is not None:
            return cached
        fname = POST_EFFECT_SHADERS.get(effect_name)
        if not fname:
            return None
        p = bundled_shader_path(fname)
        if not p.is_file():
            return None
        shd = rl.load_shader("", str(p))
        self._post_shaders[effect_name] = shd
        return shd

    def _apply_2d_lightmap_pass(self, src_rt: Any, dst_rt: Any, lighting_2d: Any) -> Any:
        shd = self._get_builtin_fs_shader("_lightmap_2d_shader", "lightmap_2d.fs")
        if shd is None or shd.id <= 0:
            return src_rt
        res_loc = rl.get_shader_location(shd, "resolution")
        if res_loc >= 0:
            rl.set_shader_value(
                shd,
                res_loc,
                rl.ffi.new("float[2]", [float(self.logical_width), float(self.logical_height)]),
                rl.ShaderUniformDataType.SHADER_UNIFORM_VEC2,
            )
        amb = lighting_2d.ambient_color
        amb_loc = rl.get_shader_location(shd, "ambientColor")
        if amb_loc >= 0:
            rl.set_shader_value(
                shd,
                amb_loc,
                rl.ffi.new("float[4]", [amb[0] / 255.0, amb[1] / 255.0, amb[2] / 255.0, 1.0]),
                rl.ShaderUniformDataType.SHADER_UNIFORM_VEC4,
            )
        active = lighting_2d.active_lights[:16]
        cnt_loc = rl.get_shader_location(shd, "lightCount")
        if cnt_loc >= 0:
            rl.set_shader_value(
                shd, cnt_loc, rl.ffi.new("int *", len(active)), rl.ShaderUniformDataType.SHADER_UNIFORM_INT
            )
        for i, lt in enumerate(active):
            loc_p = rl.get_shader_location(shd, f"lightPos[{i}]")
            if loc_p >= 0:
                rl.set_shader_value(
                    shd,
                    loc_p,
                    rl.ffi.new("float[2]", [float(lt.x), float(lt.y)]),
                    rl.ShaderUniformDataType.SHADER_UNIFORM_VEC2,
                )
            loc_r = rl.get_shader_location(shd, f"lightRadius[{i}]")
            if loc_r >= 0:
                rl.set_shader_value(
                    shd,
                    loc_r,
                    rl.ffi.new("float *", float(lt.radius)),
                    rl.ShaderUniformDataType.SHADER_UNIFORM_FLOAT,
                )
            loc_c = rl.get_shader_location(shd, f"lightColor[{i}]")
            if loc_c >= 0:
                rl.set_shader_value(
                    shd,
                    loc_c,
                    rl.ffi.new("float[4]", [lt.color[0] / 255.0, lt.color[1] / 255.0, lt.color[2] / 255.0, 1.0]),
                    rl.ShaderUniformDataType.SHADER_UNIFORM_VEC4,
                )
            loc_i = rl.get_shader_location(shd, f"lightIntensity[{i}]")
            if loc_i >= 0:
                rl.set_shader_value(
                    shd,
                    loc_i,
                    rl.ffi.new("float *", float(lt.intensity)),
                    rl.ShaderUniformDataType.SHADER_UNIFORM_FLOAT,
                )

        rl.begin_texture_mode(dst_rt)
        rl.clear_background(rl.BLACK)
        rl.begin_shader_mode(shd)
        src_rec = rl.Rectangle(0.0, 0.0, float(self.logical_width), -float(self.logical_height))
        dst_rec = rl.Rectangle(0.0, 0.0, float(self.logical_width), float(self.logical_height))
        rl.draw_texture_pro(src_rt.texture, src_rec, dst_rec, rl.Vector2(0.0, 0.0), 0.0, rl.WHITE)
        rl.end_shader_mode()
        rl.end_texture_mode()
        return dst_rt

    def _apply_post_process_chain(self, src_rt: Any, vfx: Any) -> tuple[Any, int]:
        entries = vfx.post_process.entries()
        if not entries or self._post_target_a is None or self._post_target_b is None:
            return (src_rt, 0)

        current = src_rt
        ping = self._post_target_a
        pong = self._post_target_b
        passes = 0

        for entry in entries:
            shd = self._get_post_shader(entry.name)
            if shd is None or shd.id <= 0:
                continue
            dst = ping if current is not ping else pong
            res_loc = rl.get_shader_location(shd, "resolution")
            if res_loc >= 0:
                rl.set_shader_value(
                    shd,
                    res_loc,
                    rl.ffi.new("float[2]", [float(self.logical_width), float(self.logical_height)]),
                    rl.ShaderUniformDataType.SHADER_UNIFORM_VEC2,
                )
            for pname, pval in entry.params.items():
                ploc = rl.get_shader_location(shd, pname)
                if ploc >= 0:
                    rl.set_shader_value(
                        shd,
                        ploc,
                        rl.ffi.new("float *", float(pval)),
                        rl.ShaderUniformDataType.SHADER_UNIFORM_FLOAT,
                    )

            rl.begin_texture_mode(dst)
            rl.clear_background(rl.BLACK)
            rl.begin_shader_mode(shd)
            # Inverted Y on OpenGL RenderTexture2D source rectangle
            src_rec = rl.Rectangle(0.0, 0.0, float(self.logical_width), -float(self.logical_height))
            dst_rec = rl.Rectangle(0.0, 0.0, float(self.logical_width), float(self.logical_height))
            rl.draw_texture_pro(current.texture, src_rec, dst_rec, rl.Vector2(0.0, 0.0), 0.0, rl.WHITE)
            rl.end_shader_mode()
            rl.end_texture_mode()
            current = dst
            passes += 1

        return (current, passes)

    def _render_3d_pass(
        self,
        procs_3d: list[Process3D],
        scene_3d: Scene3D,
        collision_3d: CollisionSystem3D | None,
        vfx: Any = None,
    ) -> tuple[int, int]:
        cam = scene_3d.active_camera
        if cam is None:
            return (0, 0)

        draw_calls = 0
        triangles = 0

        self._upload_lighting_uniforms(scene_3d, cam)

        cpos = cam.render_position
        ctgt = cam.render_target
        rl_cam = rl.Camera3D(
            rl.Vector3(cpos.x, cpos.y, cpos.z),
            rl.Vector3(ctgt.x, ctgt.y, ctgt.z),
            rl.Vector3(cam.up.x, cam.up.y, cam.up.z),
            float(cam.fov),
            int(
                rl.CameraProjection.CAMERA_ORTHOGRAPHIC
                if cam.projection == "orthographic"
                else rl.CameraProjection.CAMERA_PERSPECTIVE
            ),
        )

        rl.begin_mode_3d(rl_cam)

        # Separate opaque 3D models vs 2.5D sprites/billboards
        model_procs: list[Process3D] = []
        sprite_procs: list[Process3D] = []
        for p3 in procs_3d:
            if not p3.visible or p3.alpha <= 0:
                continue
            if p3.sprite_mode is not None:
                sprite_procs.append(p3)
            elif p3.model is not None or p3.mesh is not None:
                model_procs.append(p3)

        wireframe = scene_3d.debug_draw.wireframe

        # 1. Draw 3D meshes / models
        for p3 in model_procs:
            mdl_obj = p3.model if not isinstance(p3.model, str) else None
            if isinstance(p3.model, str):
                from ..models import load_model

                try:
                    mdl_obj = load_model(p3.model)
                    p3.model = mdl_obj
                except FileNotFoundError:
                    continue

            rl_mdl = self._ensure_gpu_model(mdl_obj, p3.mesh)
            if rl_mdl is None:
                continue

            custom_shd = self._ensure_gpu_shader(p3.shader) if p3.shader is not None else None
            if custom_shd is not None:
                rl.begin_shader_mode(custom_shd)

            axis, ang_deg = euler_deg_to_axis_angle(p3.rx, p3.ry, p3.rz)
            pos_v = rl.Vector3(p3.x, p3.y, p3.z)
            axis_v = rl.Vector3(axis.x, axis.y, axis.z)
            scale_v = rl.Vector3(p3.scale_x, p3.scale_y, p3.scale_z)
            tint = (
                _rl_color(p3._flash_color, alpha_override=p3.alpha)
                if getattr(p3, "_flash_frames", 0) > 0
                else _rl_color(p3.color, alpha_override=p3.alpha)
            )

            if wireframe:
                rl.draw_model_wires_ex(rl_mdl, pos_v, axis_v, ang_deg, scale_v, tint)
            else:
                rl.draw_model_ex(rl_mdl, pos_v, axis_v, ang_deg, scale_v, tint)

            if custom_shd is not None:
                rl.end_shader_mode()

            # Directional shadow disc when a shadow-casting directional Light3D is active
            if p3.cast_shadow and collision_3d is not None and any(
                lt.enabled and lt.cast_shadows for lt in scene_3d.lights
            ):
                gy = collision_3d.ground_height_below(p3.x, p3.y, p3.z, max_distance=15.0, ignore=p3)
                if gy is not None:
                    shadow_rad = max(0.3, max(abs(p3.scale_x), abs(p3.scale_z)) * 0.55)
                    rl.draw_cylinder(
                        rl.Vector3(p3.x, gy + 0.015, p3.z),
                        shadow_rad,
                        shadow_rad,
                        0.01,
                        16,
                        rl.Color(0, 0, 0, 95),
                    )
                    draw_calls += 1
                    triangles += 16

            draw_calls += 1
            if p3.mesh is not None:
                triangles += int(p3.mesh.triangle_count)
            elif mdl_obj is not None:
                triangles += int(mdl_obj.triangle_count)

        # 2b. Render 3D pooled ParticleEmitters, Trails, and TelegraphDecals
        if vfx is not None:
            if vfx.telegraphs:
                for dec in vfx.telegraphs:
                    if dec.mode != "3d" or not dec.active:
                        continue
                    gy = float(dec.y) + 0.03
                    fill_col = _rl_color(dec.color, alpha_override=dec.fill_alpha)
                    border_col = _rl_color(dec.color, alpha_override=dec.border_alpha)
                    prog = max(0.0, min(1.0, float(dec.progress)))
                    if dec.shape == "circle":
                        rad = max(0.05, float(dec.radius))
                        rl.draw_cylinder(
                            rl.Vector3(dec.x, gy, dec.z),
                            rad * prog,
                            rad * prog,
                            0.015,
                            24,
                            fill_col,
                        )
                        rl.draw_circle_3d(
                            rl.Vector3(dec.x, gy + 0.01, dec.z),
                            rad,
                            rl.Vector3(1.0, 0.0, 0.0),
                            90.0,
                            border_col,
                        )
                        draw_calls += 2
                        triangles += 24
                    elif dec.shape == "cone":
                        rad = max(0.05, float(dec.radius))
                        ang_rad = math.radians(dec.angle)
                        half_arc = math.radians(dec.arc_deg * 0.5)
                        segs = 12
                        prev_out = None
                        for i in range(segs + 1):
                            a = ang_rad - half_arc + (2.0 * half_arc) * (i / segs)
                            px = dec.x + math.cos(a) * rad
                            pz = dec.z + math.sin(a) * rad
                            cur_out = rl.Vector3(px, gy, pz)
                            if i in (0, segs):
                                rl.draw_line_3d(rl.Vector3(dec.x, gy, dec.z), cur_out, border_col)
                            if prev_out is not None:
                                rl.draw_line_3d(prev_out, cur_out, border_col)
                                if prog > 0.01:
                                    a0 = ang_rad - half_arc + (2.0 * half_arc) * ((i - 1) / segs)
                                    p0 = rl.Vector3(dec.x + math.cos(a0) * rad * prog, gy, dec.z + math.sin(a0) * rad * prog)
                                    p1 = rl.Vector3(dec.x + math.cos(a) * rad * prog, gy, dec.z + math.sin(a) * rad * prog)
                                    rl.draw_triangle_3d(rl.Vector3(dec.x, gy, dec.z), p1, p0, fill_col)
                            prev_out = cur_out
                        draw_calls += 2
                        triangles += segs
                    else:  # line / rect on XZ ground plane
                        length = max(0.05, float(dec.length))
                        half_w = max(0.05, float(dec.width) * 0.5)
                        ang_rad = math.radians(dec.angle)
                        fx, fz = math.cos(ang_rad), math.sin(ang_rad)
                        rx, rz = -fz * half_w, fx * half_w
                        c0 = rl.Vector3(dec.x - rx, gy, dec.z - rz)
                        c1 = rl.Vector3(dec.x + rx, gy, dec.z + rz)
                        c2 = rl.Vector3(dec.x + fx * length + rx, gy, dec.z + fz * length + rz)
                        c3 = rl.Vector3(dec.x + fx * length - rx, gy, dec.z + fz * length - rz)
                        rl.draw_line_3d(c0, c1, border_col)
                        rl.draw_line_3d(c1, c2, border_col)
                        rl.draw_line_3d(c2, c3, border_col)
                        rl.draw_line_3d(c3, c0, border_col)
                        if prog > 0.01:
                            plen = length * prog
                            f2 = rl.Vector3(dec.x + fx * plen + rx, gy, dec.z + fz * plen + rz)
                            f3 = rl.Vector3(dec.x + fx * plen - rx, gy, dec.z + fz * plen - rz)
                            rl.draw_triangle_3d(c0, f2, c1, fill_col)
                            rl.draw_triangle_3d(c0, f3, f2, fill_col)
                        draw_calls += 2
                        triangles += 2

            if vfx.trails:
                for trail in vfx.trails:
                    if trail.mode != "3d":
                        continue
                    pts = trail.iter_points()
                    for i in range(1, len(pts)):
                        p0, p1 = pts[i - 1], pts[i]
                        age_ratio = max(0.0, min(1.0, p1.age / max(1e-5, p1.lifetime)))
                        _w, col, alpha = trail.sample_style(age_ratio)
                        rl.draw_line_3d(
                            rl.Vector3(p0.x, p0.y, p0.z),
                            rl.Vector3(p1.x, p1.y, p1.z),
                            _rl_color(col, alpha_override=alpha),
                        )
                        draw_calls += 1
                        triangles += 2

            if vfx.emitters:
                for emitter in vfx.emitters:
                    if emitter.mode != "3d":
                        continue
                    for pt in emitter.iter_active():
                        sz = max(0.03, float(pt.size) * 0.1)
                        rl.draw_cube(
                            rl.Vector3(pt.x, pt.y, pt.z),
                            sz,
                            sz,
                            sz,
                            _rl_color(pt.color, alpha_override=pt.alpha),
                        )
                        draw_calls += 1
                        triangles += 12

        # 2. Draw 2.5D blob shadows & alpha-cutout sprites sorted far-to-near from camera
        if sprite_procs:
            cam_pos = cam.position
            sprite_procs.sort(
                key=lambda p: (
                    (p.x - cam_pos.x) ** 2 + (p.y - cam_pos.y) ** 2 + (p.z - cam_pos.z) ** 2
                ),
                reverse=True,
            )

            # Blob shadows first (flat dark translucent disc on floor below sprite)
            for p3 in sprite_procs:
                if not p3.blob_shadow or collision_3d is None:
                    continue
                gy = collision_3d.ground_height_below(
                    p3.x,
                    p3.y,
                    p3.z,
                    max_distance=p3.blob_shadow_max_dist,
                    ignore=p3,
                )
                if gy is not None:
                    height_above = max(0.0, p3.y - gy)
                    shrink = max(0.35, 1.0 - height_above * 0.08)
                    rad = p3.blob_shadow_radius * shrink
                    sh_alpha = int(125 * shrink)
                    rl.draw_cylinder(
                        rl.Vector3(p3.x, gy + 0.02, p3.z),
                        rad,
                        rad,
                        0.01,
                        16,
                        rl.Color(0, 0, 0, sh_alpha),
                    )
                    draw_calls += 1
                    triangles += 16

            # 2.5D sprites with alpha-cutout fragment shader
            use_cutout = self._alpha_cutout_shader is not None and self._alpha_cutout_shader.id > 0
            if use_cutout:
                rl.begin_shader_mode(self._alpha_cutout_shader)

            for p3 in sprite_procs:
                fpg_obj = p3.resolve_fpg()
                if fpg_obj is None or p3.graph is None:
                    continue
                sprite = fpg_obj.get(p3.graph)
                if sprite is None:
                    continue
                tex = self._upload_surface_texture(sprite.surface, smooth=False)
                ppu = max(1.0, float(p3.pixels_per_unit))
                wu = sprite.width / ppu
                hu = sprite.height / ppu
                tint = _rl_color(p3.color, alpha_override=p3.alpha)

                if p3.sprite_mode == "quad_upright":
                    self._draw_upright_quad_3d(tex, p3, wu, hu)
                else:
                    src_w = -float(sprite.width) if (p3.flags & FLAG_FLIP_H) else float(sprite.width)
                    src_h = -float(sprite.height) if (p3.flags & FLAG_FLIP_V) else float(sprite.height)
                    src_rect = rl.Rectangle(0.0, 0.0, src_w, src_h)
                    up_vec = rl.Vector3(0.0, 1.0, 0.0)
                    size_v = rl.Vector2(wu * abs(p3.scale_x), hu * abs(p3.scale_y))
                    origin_v = rl.Vector2(size_v.x * 0.5, size_v.y * 0.5)
                    rl.draw_billboard_pro(
                        rl_cam,
                        tex,
                        src_rect,
                        rl.Vector3(p3.x, p3.y, p3.z),
                        up_vec,
                        size_v,
                        origin_v,
                        float(p3.rz),
                        tint,
                    )
                draw_calls += 1
                triangles += 2

            if use_cutout:
                rl.end_shader_mode()

        # 3. DebugDraw3D overlays (grid, XYZ axes, colliders, raycasts)
        dbg = scene_3d.debug_draw
        if dbg.grid:
            rl.draw_grid(20, 1.0)
        if dbg.axes:
            rl.draw_line_3d(rl.Vector3(0, 0, 0), rl.Vector3(3, 0, 0), rl.Color(239, 68, 68, 255))
            rl.draw_line_3d(rl.Vector3(0, 0, 0), rl.Vector3(0, 3, 0), rl.Color(34, 197, 94, 255))
            rl.draw_line_3d(rl.Vector3(0, 0, 0), rl.Vector3(0, 0, 3), rl.Color(59, 130, 246, 255))
        if dbg.colliders:
            for p3 in procs_3d:
                aabb = p3.world_aabb()
                if aabb is not None:
                    c = aabb.center
                    s = aabb.size
                    rl.draw_cube_wires_v(
                        rl.Vector3(c.x, c.y, c.z),
                        rl.Vector3(s.x, s.y, s.z),
                        rl.Color(74, 222, 128, 255),
                    )
            if collision_3d is not None:
                for sc in collision_3d.static_colliders:
                    c = sc.aabb.center
                    s = sc.aabb.size
                    rl.draw_cube_wires_v(
                        rl.Vector3(c.x, c.y, c.z),
                        rl.Vector3(s.x, s.y, s.z),
                        rl.Color(251, 146, 60, 255),
                    )
        if dbg.raycasts and collision_3d is not None:
            for orig, end_pt, did_hit in collision_3d.recent_rays:
                rcol = rl.Color(250, 204, 21, 255) if did_hit else rl.Color(148, 163, 184, 200)
                rl.draw_line_3d(
                    rl.Vector3(orig.x, orig.y, orig.z),
                    rl.Vector3(end_pt.x, end_pt.y, end_pt.z),
                    rcol,
                )

        rl.end_mode_3d()
        return (draw_calls, triangles)

    def _draw_2d_scroll_manager(
        self,
        scroll_manager: ScrollManager,
        regs: dict[int, Rect],
    ) -> int:
        calls = 0
        for scroll in scroll_manager.iter_scrolls():
            vp = regs.get(scroll.region, regs[0])
            rl.begin_scissor_mode(vp.left, vp.top, vp.width, vp.height)
            # Parallax image layers
            for layer in scroll.layers:
                tex = self._upload_surface_texture(layer.surface, smooth=False)
                sw, sh = layer.surface.get_size()
                if sw <= 0 or sh <= 0:
                    continue
                ox = (scroll.camera.x * layer.parallax_x) + layer.offset_x
                oy = (scroll.camera.y * layer.parallax_y) + layer.offset_y
                if layer.tile_x:
                    start_x = vp.left - (int(math.floor(ox)) % sw)
                    xs = list(range(start_x, vp.right, sw))
                else:
                    xs = [round(vp.left - ox)]
                if layer.tile_y:
                    start_y = vp.top - (int(math.floor(oy)) % sh)
                    ys = list(range(start_y, vp.bottom, sh))
                else:
                    ys = [round(vp.top - oy)]
                for y in ys:
                    for x in xs:
                        rl.draw_texture(tex, int(x), int(y), rl.WHITE)
                        calls += 1

            # Tilemap layers
            tmap = scroll.tilemap
            if tmap is not None and tmap.fpg is not None:
                ts = tmap.tile_size
                for tlayer in tmap.layers:
                    ox = scroll.camera.x * tlayer.parallax_x
                    oy = scroll.camera.y * tlayer.parallax_y
                    min_col = max(0, math.floor(ox / ts))
                    max_col = min(tmap.width - 1, math.floor((ox + vp.width) / ts) + 1)
                    min_row = max(0, math.floor(oy / ts))
                    max_row = min(tmap.height - 1, math.floor((oy + vp.height) / ts) + 1)
                    for row in range(min_row, max_row + 1):
                        if row >= len(tlayer.tiles):
                            continue
                        tile_row = tlayer.tiles[row]
                        draw_y = round(vp.top + row * ts - oy)
                        for col in range(min_col, max_col + 1):
                            if col >= len(tile_row):
                                continue
                            gid = tile_row[col]
                            if gid == 0:
                                continue
                            sprite = tmap.fpg.get(gid)
                            if sprite is None:
                                continue
                            tex = self._upload_surface_texture(sprite.surface, smooth=False)
                            draw_x = round(vp.left + col * ts - ox)
                            rl.draw_texture(tex, int(draw_x), int(draw_y), rl.WHITE)
                            calls += 1
            rl.end_scissor_mode()
        return calls

    def _draw_2d_process(
        self,
        proc: Process,
        scroll_manager: ScrollManager | None,
        regs: dict[int, Rect],
        vfx: Any = None,
    ) -> bool:
        if not getattr(proc, "visible", True) or proc.graph is None or proc.graph == 0 or proc.alpha <= 0 or proc.size <= 0:
            return False
        fpg_obj = proc.resolve_fpg()
        if fpg_obj is None:
            return False
        sprite = fpg_obj.get(proc.graph)
        if sprite is None:
            return False

        cam_x, cam_y = 0.0, 0.0
        if proc.scroll_id is not None and scroll_manager is not None:
            sc = scroll_manager.get(proc.scroll_id)
            if sc is not None:
                cam_x, cam_y = sc.camera.render_x, sc.camera.render_y
        if vfx is not None and vfx.global_shake.active:
            cam_x -= vfx.global_shake.offset_x
            cam_y -= vfx.global_shake.offset_y

        tex = self._upload_surface_texture(sprite.surface, smooth=False)
        sw, sh = sprite.width, sprite.height
        scale = max(0.01, float(proc.size) / 100.0)
        flip_h = bool(proc.flags & FLAG_FLIP_H)
        flip_v = bool(proc.flags & FLAG_FLIP_V)

        pivot_x, pivot_y = sprite.get_control_point(0)
        if flip_h:
            pivot_x = sw - pivot_x
        if flip_v:
            pivot_y = sh - pivot_y

        src_rect = rl.Rectangle(
            0.0,
            0.0,
            -float(sw) if flip_h else float(sw),
            -float(sh) if flip_v else float(sh),
        )
        dst_rect = rl.Rectangle(
            float(proc.x - cam_x),
            float(proc.y - cam_y),
            float(sw) * scale,
            float(sh) * scale,
        )
        origin = rl.Vector2(float(pivot_x) * scale, float(pivot_y) * scale)
        # Raylib draw_texture_pro rotates clockwise; DIV angle is counter-clockwise
        rl_angle = -float(proc.angle)
        tint = rl.Color(255, 255, 255, max(0, min(255, int(proc.alpha))))

        use_scissor = proc.region != 0
        if use_scissor:
            clip = regs.get(proc.region, regs[0])
            rl.begin_scissor_mode(clip.left, clip.top, clip.width, clip.height)

        active_shd = None
        if getattr(proc, "_flash_frames", 0) > 0:
            fshd = self._get_builtin_fs_shader("_hit_flash_shader", "hit_flash.fs")
            if fshd is not None and fshd.id > 0:
                fc = getattr(proc, "_flash_color", (255, 255, 255))
                loc_c = rl.get_shader_location(fshd, "flashColor")
                if loc_c >= 0:
                    rl.set_shader_value(
                        fshd,
                        loc_c,
                        rl.ffi.new("float[4]", [fc[0] / 255.0, fc[1] / 255.0, fc[2] / 255.0, 1.0]),
                        rl.ShaderUniformDataType.SHADER_UNIFORM_VEC4,
                    )
                loc_a = rl.get_shader_location(fshd, "flashAmount")
                if loc_a >= 0:
                    rl.set_shader_value(
                        fshd,
                        loc_a,
                        rl.ffi.new("float *", 1.0),
                        rl.ShaderUniformDataType.SHADER_UNIFORM_FLOAT,
                    )
                rl.begin_shader_mode(fshd)
                active_shd = fshd
        elif getattr(proc, "_palette_map", None):
            pshd = self._get_builtin_fs_shader("_palette_swap_shader", "palette_swap.fs")
            if pshd is not None and pshd.id > 0:
                pairs = list(proc._palette_map.items())[:8]
                loc_n = rl.get_shader_location(pshd, "swapCount")
                if loc_n >= 0:
                    rl.set_shader_value(
                        pshd,
                        loc_n,
                        rl.ffi.new("int *", len(pairs)),
                        rl.ShaderUniformDataType.SHADER_UNIFORM_INT,
                    )
                for i, (scol, dcol) in enumerate(pairs):
                    loc_s = rl.get_shader_location(pshd, f"srcColors[{i}]")
                    if loc_s >= 0:
                        rl.set_shader_value(
                            pshd,
                            loc_s,
                            rl.ffi.new("float[4]", [scol[0] / 255.0, scol[1] / 255.0, scol[2] / 255.0, 1.0]),
                            rl.ShaderUniformDataType.SHADER_UNIFORM_VEC4,
                        )
                    loc_d = rl.get_shader_location(pshd, f"dstColors[{i}]")
                    if loc_d >= 0:
                        rl.set_shader_value(
                            pshd,
                            loc_d,
                            rl.ffi.new("float[4]", [dcol[0] / 255.0, dcol[1] / 255.0, dcol[2] / 255.0, 1.0]),
                            rl.ShaderUniformDataType.SHADER_UNIFORM_VEC4,
                        )
                rl.begin_shader_mode(pshd)
                active_shd = pshd

        rl.draw_texture_pro(tex, src_rect, dst_rect, origin, rl_angle, tint)
        if active_shd is not None:
            rl.end_shader_mode()
        if use_scissor:
            rl.end_scissor_mode()
        return True

    def _draw_ui_document(
        self,
        doc_surface: Surface,
        region_rect: Rect | None = None,
    ) -> None:
        tex = self._upload_surface_texture(doc_surface, smooth=False)
        if region_rect is not None:
            rl.begin_scissor_mode(region_rect.left, region_rect.top, region_rect.width, region_rect.height)
        rl.draw_texture(tex, 0, 0, rl.WHITE)
        if region_rect is not None:
            rl.end_scissor_mode()

    def _draw_text_manager(
        self,
        text_manager: TextManager,
        regs: dict[int, Rect],
    ) -> int:
        calls = 0
        for entry in text_manager.iter_ordered():
            content = entry.text() if callable(entry.text) else str(entry.text)
            if not content:
                continue
            font = self._get_rl_font(entry.font_path, entry.font_size)
            spacing = max(0.5, entry.font_size * 0.05)
            meas = rl.measure_text_ex(font, content, float(entry.font_size), spacing)
            draw_x = float(entry.x)
            if entry.align == "center":
                draw_x -= meas.x * 0.5
            elif entry.align == "right":
                draw_x -= meas.x
            draw_y = float(entry.y)
            if entry.valign == "middle":
                draw_y -= meas.y * 0.5
            elif entry.valign == "bottom":
                draw_y -= meas.y

            use_scissor = entry.region != 0
            if use_scissor:
                clip = regs.get(entry.region, regs[0])
                rl.begin_scissor_mode(clip.left, clip.top, clip.width, clip.height)
            rl.draw_text_ex(
                font,
                content,
                rl.Vector2(round(draw_x), round(draw_y)),
                float(entry.font_size),
                spacing,
                _rl_color(entry.color),
            )
            if use_scissor:
                rl.end_scissor_mode()
            calls += 1
        return calls

    def _collect_ui_surfaces(
        self,
        ui_manager: UIManager,
        size: tuple[int, int],
        coordinate_space: str,
    ) -> list[tuple[int, int, Surface, int]]:
        """Render dirty UI documents to cached CPU `Surface`s and return `(z, idx, surf, region)`."""
        out: list[tuple[int, int, Surface, int]] = []
        vw, vh = max(1, int(size[0])), max(1, int(size[1]))
        hl_target = getattr(ui_manager, "_highlight_target", None)
        for idx, doc in enumerate(ui_manager.documents):
            if doc.coordinate_space != coordinate_space:
                continue
            can_draw, _ = ui_manager._doc_lifecycle_flags(doc)
            if not can_draw:
                continue
            surf = ui_manager.renderer.render_document(doc, (vw, vh))
            if hl_target is not None and hl_target[0] == doc.doc_id:
                hl_node = doc.get_node(hl_target[1])
                if hl_node is not None:
                    surf = surf.copy()
                    ui_manager.renderer.draw_highlight_overlay(surf, hl_node)
            out.append((doc.z, idx, surf, doc.region))
        return out

    def render_frame(
        self,
        processes: list[Process],
        scroll_manager: ScrollManager | None = None,
        text_manager: TextManager | None = None,
        ui_manager: UIManager | None = None,
        scene_3d: Scene3D | None = None,
        collision_3d: CollisionSystem3D | None = None,
        regions: dict[int, Rect] | None = None,
        clear_color: tuple[int, int, int] = (15, 17, 26),
        transform_cache: TransformCache | None = None,
        vfx: Any = None,
        lighting_2d: Any = None,
    ) -> None:
        from ..process3d import Process3D

        if not self._initialized:
            self.init()

        regs = regions or {0: Rect(0, 0, self.logical_width, self.logical_height)}
        draw_calls = 0
        triangles = 0

        procs_3d: list[Process3D] = []
        procs_2d: list[Process] = []
        for p in processes:
            if isinstance(p, Process3D):
                procs_3d.append(p)
            else:
                procs_2d.append(p)

        # ---- Render logical resolution into RenderTexture2D ----
        rl.begin_texture_mode(self._render_target)
        rl.clear_background(_rl_color(clear_color))

        # Pass 1: 3D & 2.5D scene
        if scene_3d is not None and scene_3d.active_camera is not None:
            if scene_3d.skybox is not None and scene_3d.skybox.enabled:
                rl.draw_rectangle_gradient_v(
                    0,
                    0,
                    self.logical_width,
                    self.logical_height,
                    _rl_color(scene_3d.skybox.top_color),
                    _rl_color(scene_3d.skybox.bottom_color),
                )
            dc3, tri3 = self._render_3d_pass(procs_3d, scene_3d, collision_3d, vfx=vfx)
            draw_calls += dc3
            triangles += tri3

        # Pass 2: 2D Scroll planes & Tilemaps
        if scroll_manager is not None:
            draw_calls += self._draw_2d_scroll_manager(scroll_manager, regs)

        # Pass 3: Z-sorted 2D processes + logical UI documents
        world_ui: list[tuple[int, int, Surface, int]] = []
        overlay_ui: list[tuple[int, int, Surface, int]] = []
        if ui_manager is not None:
            for ui_z, idx, surf, reg_id in self._collect_ui_surfaces(
                ui_manager, (self.logical_width, self.logical_height), "logical"
            ):
                if ui_z < -1000:
                    overlay_ui.append((ui_z, idx, surf, reg_id))
                else:
                    world_ui.append((ui_z, idx, surf, reg_id))

        draw_queue: list[tuple[int, int, int, int, Any]] = [
            (-int(p.z), 0, p.id, 0, p) for p in procs_2d
        ]
        for ui_z, idx, surf, reg_id in world_ui:
            draw_queue.append((-ui_z, 1, idx, 1, (surf, reg_id)))
        draw_queue.sort(key=lambda entry: (entry[0], entry[1], entry[2]))

        for _neg_z, _kprio, _tid, kind, payload in draw_queue:
            if kind == 1:
                surf, reg_id = payload
                reg_rect = regs.get(reg_id, regs[0]) if reg_id != 0 else None
                self._draw_ui_document(surf, reg_rect)
                draw_calls += 1
                triangles += 2
            else:
                if self._draw_2d_process(payload, scroll_manager, regs, vfx=vfx):
                    draw_calls += 1
                    triangles += 2

        # Pass 3b: 2D TelegraphDecals, Afterimages, Trails, and pooled ParticleEmitters
        if vfx is not None:
            shake_ox = vfx.global_shake.offset_x if vfx.global_shake.active else 0.0
            shake_oy = vfx.global_shake.offset_y if vfx.global_shake.active else 0.0

            if vfx.telegraphs:
                for dec in vfx.telegraphs:
                    if dec.mode != "2d" or not dec.active:
                        continue
                    cx = float(dec.x) + shake_ox
                    cy = float(dec.y) + shake_oy
                    fill_col = _rl_color(dec.color, alpha_override=dec.fill_alpha)
                    border_col = _rl_color(dec.color, alpha_override=dec.border_alpha)
                    prog = max(0.0, min(1.0, float(dec.progress)))
                    if dec.shape == "circle":
                        rad = max(1.0, float(dec.radius))
                        if prog > 0.01:
                            rl.draw_circle_v(rl.Vector2(cx, cy), rad * prog, fill_col)
                        rl.draw_circle_lines_v(rl.Vector2(cx, cy), rad, border_col)
                        draw_calls += 2
                        triangles += 24
                    elif dec.shape == "cone":
                        rad = max(1.0, float(dec.radius))
                        start_a = float(dec.angle) - float(dec.arc_deg) * 0.5
                        end_a = float(dec.angle) + float(dec.arc_deg) * 0.5
                        if prog > 0.01:
                            rl.draw_circle_sector(rl.Vector2(cx, cy), rad * prog, start_a, end_a, 16, fill_col)
                        rl.draw_circle_sector_lines(rl.Vector2(cx, cy), rad, start_a, end_a, 16, border_col)
                        draw_calls += 2
                        triangles += 16
                    else:  # line / rect
                        length = max(1.0, float(dec.length))
                        width = max(1.0, float(dec.width))
                        ang_rad = math.radians(dec.angle)
                        ex = cx + math.cos(ang_rad) * length
                        ey = cy + math.sin(ang_rad) * length
                        rl.draw_line_ex(rl.Vector2(cx, cy), rl.Vector2(ex, ey), width, _rl_color(dec.color, alpha_override=max(20, dec.fill_alpha // 2)))
                        if prog > 0.01:
                            px = cx + math.cos(ang_rad) * (length * prog)
                            py = cy + math.sin(ang_rad) * (length * prog)
                            rl.draw_line_ex(rl.Vector2(cx, cy), rl.Vector2(px, py), width, fill_col)
                        rl.draw_line_ex(rl.Vector2(cx, cy), rl.Vector2(ex, ey), 2.0, border_col)
                        draw_calls += 2
                        triangles += 4

            if vfx.afterimages:
                for gh in vfx.afterimages:
                    if gh.mode != "2d" or not gh.active or gh.fpg is None:
                        continue
                    sprite = gh.fpg.get(gh.graph)
                    if sprite is None:
                        continue
                    cam_x, cam_y = 0.0, 0.0
                    if gh.scroll_id is not None and scroll_manager is not None:
                        sc = scroll_manager.get(gh.scroll_id)
                        if sc is not None:
                            cam_x, cam_y = sc.camera.render_x, sc.camera.render_y
                    cam_x -= shake_ox
                    cam_y -= shake_oy
                    tex = self._upload_surface_texture(sprite.surface, smooth=False)
                    sw, sh = sprite.width, sprite.height
                    scale = max(0.01, float(gh.size) / 100.0)
                    flip_h = bool(gh.flags & FLAG_FLIP_H)
                    flip_v = bool(gh.flags & FLAG_FLIP_V)
                    pivot_x, pivot_y = sprite.get_control_point(0)
                    if flip_h:
                        pivot_x = sw - pivot_x
                    if flip_v:
                        pivot_y = sh - pivot_y
                    src_rect = rl.Rectangle(0.0, 0.0, -float(sw) if flip_h else float(sw), -float(sh) if flip_v else float(sh))
                    dst_rect = rl.Rectangle(float(gh.x - cam_x), float(gh.y - cam_y), float(sw) * scale, float(sh) * scale)
                    rl.draw_texture_pro(
                        tex,
                        src_rect,
                        dst_rect,
                        rl.Vector2(float(pivot_x) * scale, float(pivot_y) * scale),
                        -float(gh.angle),
                        _rl_color(gh.color, alpha_override=gh.current_alpha),
                    )
                    draw_calls += 1
                    triangles += 2

            if vfx.trails:
                for trail in vfx.trails:
                    if trail.mode != "2d":
                        continue
                    pts = trail.iter_points()
                    for i in range(1, len(pts)):
                        p0, p1 = pts[i - 1], pts[i]
                        age_ratio = max(0.0, min(1.0, p1.age / max(1e-5, p1.lifetime)))
                        w, col, alpha = trail.sample_style(age_ratio)
                        rl.draw_line_ex(
                            rl.Vector2(p0.x + shake_ox, p0.y + shake_oy),
                            rl.Vector2(p1.x + shake_ox, p1.y + shake_oy),
                            max(1.0, w),
                            _rl_color(col, alpha_override=alpha),
                        )
                        draw_calls += 1
                        triangles += 2

            if vfx.emitters:
                for emitter in vfx.emitters:
                    if emitter.mode != "2d":
                        continue
                    for pt in emitter.iter_active():
                        sz = max(1, round(pt.size))
                        half = sz // 2
                        rl.draw_rectangle(
                            round(pt.x) - half,
                            round(pt.y) - half,
                            sz,
                            sz,
                            _rl_color(pt.color, alpha_override=pt.alpha),
                        )
                        draw_calls += 1
                        triangles += 2

        # Pass 4: Dynamic TextManager overlays (default z=-1000)
        if text_manager is not None and len(text_manager) > 0:
            draw_calls += self._draw_text_manager(text_manager, regs)

        # Pass 5: High-priority logical overlay UI (z < -1000)
        if overlay_ui:
            overlay_ui.sort(key=lambda e: (-e[0], e[1]))
            for _ui_z, _idx, surf, reg_id in overlay_ui:
                reg_rect = regs.get(reg_id, regs[0]) if reg_id != 0 else None
                self._draw_ui_document(surf, reg_rect)
                draw_calls += 1
                triangles += 2

        rl.end_texture_mode()

        # Pass 6: Optional 2D Lightmap + Ping-Pong Post-Processing Shader Chain
        final_rt = self._render_target
        if lighting_2d is not None and lighting_2d.enabled and self._post_target_b is not None:
            final_rt = self._apply_2d_lightmap_pass(final_rt, self._post_target_b, lighting_2d)
            draw_calls += 1
        if vfx is not None and len(vfx.post_process) > 0:
            final_rt, fx_passes = self._apply_post_process_chain(final_rt, vfx)
            draw_calls += fx_passes

        # ---- Present final logical RenderTexture2D scaled to native window + crisp window-space UI ----
        win_w, win_h = self.window_size()
        rl.begin_drawing()
        rl.clear_background(_rl_color(clear_color))

        # OpenGL FBO textures are vertically inverted -> negative height in source Rectangle
        src_rt = rl.Rectangle(0.0, 0.0, float(self.logical_width), -float(self.logical_height))
        dst_rt = rl.Rectangle(0.0, 0.0, float(win_w), float(win_h))
        rl.draw_texture_pro(final_rt.texture, src_rt, dst_rt, rl.Vector2(0.0, 0.0), 0.0, rl.WHITE)

        if ui_manager is not None:
            win_ui = self._collect_ui_surfaces(ui_manager, (win_w, win_h), "window")
            win_ui.sort(key=lambda e: (-e[0], e[1]))
            for _ui_z, _idx, surf, _reg in win_ui:
                self._draw_ui_document(surf, None)
                draw_calls += 1
                triangles += 2

        rl.end_drawing()

        self.last_draw_calls = draw_calls
        self.last_triangles = triangles

    # ---- Audio (Raylib miniaudio) ----

    def load_sound(self, path: Path) -> SoundHandle | None:
        if not self._audio_initialized:
            return None
        try:
            snd = rl.load_sound(str(path))
            self._owned_sounds.append(snd)
            return SoundHandle(path=path, name=path.name, backend_data=snd)
        except Exception:
            return None

    def play_sound(
        self,
        handle: SoundHandle,
        volume: float = 1.0,
        pan: float = 0.0,
        pitch: float = 1.0,
        loops: int = 0,
    ) -> bool:
        if not self._audio_initialized or handle.backend_data is None:
            return False
        snd = handle.backend_data
        try:
            rl.set_sound_volume(snd, max(0.0, min(1.0, float(volume))))
            # Raylib pan: 0.5 = center, 1.0 = full left, 0.0 = full right
            rl_pan = max(0.0, min(1.0, 0.5 - 0.5 * float(pan)))
            rl.set_sound_pan(snd, rl_pan)
            rl.set_sound_pitch(snd, max(0.1, min(4.0, float(pitch))))
            rl.play_sound(snd)
            return True
        except Exception:
            return False

    def play_music(self, path: Path, loops: int = -1, volume: float = 1.0) -> bool:
        if not self._audio_initialized:
            return False
        self.stop_music()
        try:
            stream = rl.load_music_stream(str(path))
            stream.looping = loops != 0
            rl.set_music_volume(stream, max(0.0, min(1.0, float(volume))))
            rl.play_music_stream(stream)
            self._music_stream = stream
            self._music_looping = loops != 0
            return True
        except Exception:
            return False

    def stop_music(self) -> None:
        if self._music_stream is not None:
            try:
                rl.stop_music_stream(self._music_stream)
                rl.unload_music_stream(self._music_stream)
            except Exception:
                pass
            self._music_stream = None

    def set_music_volume(self, volume: float) -> None:
        if self._music_stream is not None:
            try:
                rl.set_music_volume(self._music_stream, max(0.0, min(1.0, float(volume))))
            except Exception:
                pass

    def play_music_stems(
        self,
        stems: dict[str, Path],
        loops: int = -1,
        volumes: dict[str, float] | None = None,
    ) -> bool:
        if not self._audio_initialized or not stems:
            return False
        self.stop_music_stems()
        loaded: dict[str, Any] = {}
        vols = volumes or {}
        try:
            for name, path in stems.items():
                stream = rl.load_music_stream(str(path))
                stream.looping = loops != 0
                vol = max(0.0, min(1.0, float(vols.get(name, 1.0))))
                rl.set_music_volume(stream, vol)
                loaded[name] = stream
            # Start all stems together for tight phase synchronization
            for stream in loaded.values():
                rl.play_music_stream(stream)
            self._music_stems = loaded
            return True
        except Exception:
            for stream in loaded.values():
                try:
                    rl.stop_music_stream(stream)
                    rl.unload_music_stream(stream)
                except Exception:
                    pass
            self._music_stems.clear()
            return False

    def set_music_stem_volume(self, name: str, volume: float) -> None:
        stream = self._music_stems.get(name)
        if stream is not None:
            try:
                rl.set_music_volume(stream, max(0.0, min(1.0, float(volume))))
            except Exception:
                pass

    def stop_music_stems(self) -> None:
        if not self._music_stems:
            return
        for stream in self._music_stems.values():
            try:
                rl.stop_music_stream(stream)
                rl.unload_music_stream(stream)
            except Exception:
                pass
        self._music_stems.clear()

    def update_audio(self) -> None:
        if self._music_stream is not None:
            try:
                rl.update_music_stream(self._music_stream)
            except Exception:
                pass
        if self._music_stems:
            for stream in self._music_stems.values():
                try:
                    rl.update_music_stream(stream)
                except Exception:
                    pass
