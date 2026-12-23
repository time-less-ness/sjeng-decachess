// A thin ink line around a piece: its back faces, a little larger, in one colour.
#include "res://shaders/mirror.gdshaderinc"

// Of the height of the window.
uniform float width = 0.0011;
// Brightness of the line (sRGB).
uniform float ink = 0.1;
// The pieces are this far above the board.
uniform float lift = 0.015;

void vertex() {
	vec3 seen = (MODELVIEW_MATRIX * vec4(VERTEX, 1.0)).xyz;
	// A little nearer (in squares), so that the board does not hide the line at the foot.
	seen -= normalize(seen) * 0.012;
	vec4 at = PROJECTION_MATRIX * vec4(seen, 1.0);
	vec4 way = PROJECTION_MATRIX * vec4(MODELVIEW_NORMAL_MATRIX * NORMAL, 0.0);
	float pixels = max(width * VIEWPORT_SIZE.y, 1.0);
	// Not wider than the gap under the piece, or the board hides the line at the foot.
	float squares_per_pixel = 2.0 * at.w / (abs(PROJECTION_MATRIX[1][1]) * VIEWPORT_SIZE.y);
	pixels = min(pixels, 0.95 * lift / squares_per_pixel);
	vec2 step_ = normalize(way.xy * VIEWPORT_SIZE + vec2(1e-6)) * pixels * 2.0 / VIEWPORT_SIZE;
	at.xy += step_ * at.w;
	POSITION = at;
}

void fragment() {
	vec3 color = vec3(ink);
#ifdef MIRROR
	color = mirror_code(color, UV.y);
#endif
	ALBEDO = to_linear(color);
}
