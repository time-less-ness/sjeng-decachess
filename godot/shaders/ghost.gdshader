// A piece of light: where the computer thinks to go. Clear in the middle, bright at the rim.
shader_type spatial;
render_mode unshaded, shadows_disabled, blend_mix, depth_draw_never;

#include "res://shaders/mirror.gdshaderinc"

// 0 to 1.
uniform float strength = 1.0;

void fragment() {
	float rim = 1.0 - clamp(dot(normalize(NORMAL), normalize(VIEW)), 0.0, 1.0);
	float light = 0.26 + 0.70 * pow(rim, 1.6);
	// It fades a little toward the foot, as if it was not all there yet.
	light *= mix(0.6, 1.0, smoothstep(0.0, 0.5, UV.y));
	ALBEDO = to_linear(mix(vec3(0.50, 0.88, 1.0), vec3(0.18, 0.62, 0.94), rim));
	ALPHA = light * strength;
}
