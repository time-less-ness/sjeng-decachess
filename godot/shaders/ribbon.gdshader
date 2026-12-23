// A thought of the computer: a ribbon of soft light on the board, from a piece to its target.
shader_type spatial;
render_mode unshaded, shadows_disabled, blend_mix, depth_draw_never, cull_disabled;

#include "res://shaders/mirror.gdshaderinc"

// All in squares.
uniform float way = 1.0;
// Half the width of the ribbon.
uniform float width = 0.1;
// A knight's ribbon is an arc: this far to the side in the middle.
uniform float bend = 0.0;
// 0 to 1.
uniform float strength = 1.0;
// 0 to 1: how far the light has come.
uniform float grown = 1.0;
// The target has a piece that would be taken.
uniform bool takes = false;
// A move of the other side: amber, not blue.
uniform bool theirs = false;

varying vec2 at;

void vertex() {
	// x: from the piece to the target.
	at = vec2(VERTEX.x + way * 0.5, VERTEX.z);
}

void fragment() {
	float t = clamp(at.x / way, 0.0, 1.0);
	float side = at.y - bend * 4.0 * t * (1.0 - t);
	float beyond = max(max(-at.x, at.x - way), 0.0);
	float d = length(vec2(beyond, side));

	float w = width * mix(0.6, 1.0, t);
	float body = 0.72 * smoothstep(w, w * 0.45, d) + 0.28 * smoothstep(2.4 * w, 0.0, d);
	// Slow waves go to the target.
	float wave = 0.5 + 0.5 * sin(at.x * 2.6 - TIME * 4.0);
	body *= mix(0.72, 1.0, wave) * mix(0.45, 1.0, smoothstep(0.0, 0.6, at.x));
	float front = grown * (way + 0.6);
	body *= smoothstep(front, front - 0.6, at.x);

	float there = smoothstep(0.75, 1.0, grown);
	float r = distance(at, vec2(way, 0.0));
	float soft = max(fwidth(r), 0.004);
	float end = takes
		? smoothstep(0.05 + soft, 0.05, abs(r - 0.42))
		: 0.75 * smoothstep(0.40, 0.05, r);
	float light = max(body, end * there);

	// The head of the arrow: its point is just before the middle of the target.
	float slope = bend * 4.0 * (1.0 - 2.0 * t) / way;
	float back = way - 0.06 - at.x;
	float across = abs(at.y - bend * 4.0 * t * (1.0 - t)) / sqrt(1.0 + slope * slope);
	float wide = 0.62 * back;
	float head = smoothstep(0.0, 0.03, wide - across) * smoothstep(0.42, 0.39, back);
	light = max(light, head * there);

	// Brighter in the middle.
	vec3 deep = theirs ? vec3(0.86, 0.48, 0.08) : vec3(0.10, 0.56, 0.86);
	vec3 bright = theirs ? vec3(1.0, 0.80, 0.36) : vec3(0.42, 0.86, 1.0);
	vec3 color = mix(deep, bright, smoothstep(0.35, 1.0, light));
	ALBEDO = to_linear(color);
	ALPHA = clamp(light * strength, 0.0, 1.0);
}
