// The top of the board, all painted here: tiles, yin and yang, frame, ink lines.
// One square is one unit. The numbers come from the picture of the old board.
shader_type spatial;
render_mode unshaded, shadows_disabled;

#include "res://shaders/mirror.gdshaderinc"

// Files and ranks.
uniform vec2 squares = vec2(10.0, 10.0);
// From the squares to the inner line, and to the edge of the board.
uniform float line_at = 0.11;
uniform float edge_at = 0.86;
uniform float line_radius = 0.26;
uniform float edge_radius = 0.25;
// Each tile is turned a little (radians).
uniform float turn = 0.0175;
// Of the shorter side of the board.
uniform float yin_yang_radius = 0.5;

// The pieces from below, upside down. See mirror.gdshaderinc.
uniform sampler2D mirror : filter_linear, repeat_disable;
// The second picture, for pieces with colours.
uniform sampler2D mirror_tint : filter_linear, repeat_disable;
uniform bool has_tint = false;
uniform float reflection = 1.0;
// Each tile leans a little its own way (radians), so reflections break at the tile edges.
uniform float lean = 0.012;
// How far the reflection of the top of a piece is spread (squares).
uniform float rough = 0.075;

// One pixel for each square, a1 first. The numbers are in board.rs, `mark`.
uniform sampler2D marks : filter_nearest, repeat_disable;

varying vec2 place;

void vertex() {
	// x: along the files. y: along the ranks, toward black. The centre is 0.
	place = vec2(VERTEX.x, -VERTEX.z);
}

// Below 0 inside a rectangle with round corners.
float round_box(vec2 p, vec2 half_size, float radius) {
	vec2 d = abs(p) - half_size + radius;
	return length(max(d, 0.0)) + min(max(d.x, d.y), 0.0) - radius;
}

// 0: outside the circle, 1: dark half, 2: light half.
int region(vec2 p) {
	float r = yin_yang_radius * min(squares.x, squares.y);
	if (dot(p, p) > r * r) {
		return 0;
	}
	vec2 lobe = vec2(r * 0.35355);
	float light = distance(p, lobe);
	float dark = distance(p, -lobe);
	float eye = r * 0.196;
	if (light < eye) {
		return 1;
	}
	if (dark < eye) {
		return 2;
	}
	if (light < r * 0.5) {
		return 2;
	}
	if (dark < r * 0.5) {
		return 1;
	}
	return p.x > p.y ? 2 : 1;
}

// Brightness on a tile. t: 0 to 1 from its top left corner, y down.
float tile(vec2 t, bool light, int part) {
	float s = t.x + t.y;
	// Distance to each edge.
	float left = t.x;
	float right = 1.0 - t.x;
	float top = t.y;
	float bottom = 1.0 - t.y;
	float c;
	if (light) {
		// Bright near the corner, then a soft step, then slowly darker.
		vec3 k = part == 0 ? vec3(1.0, 0.115, 0.14) : part == 1 ? vec3(0.945, 0.145, 0.16) : vec3(1.0, 0.02, 0.035);
		c = k.x - k.y * smoothstep(0.4, 0.9, s) - k.z * max(s - 0.85, 0.0);
		// A bright line at the right and below.
		float shine = max(smoothstep(0.032, 0.02, right), smoothstep(0.05, 0.036, bottom));
		c = mix(c, 1.0, 0.8 * shine);
		// Dark ink at the left and below. It gets thin along the edge.
		float ink = smoothstep(1.2, 0.8, left / (0.034 * (1.0 - 0.95 * t.y)));
		ink = max(ink, smoothstep(1.2, 0.8, bottom / (0.03 * (0.05 + 0.95 * t.x))));
		c = mix(c, 0.02, ink);
	} else {
		// A reflection of light in the corner of a dark gloss tile.
		vec2 k = part == 0 ? vec2(0.047, 0.56) : part == 1 ? vec2(0.02, 0.35) : vec2(0.192, 0.78);
		float gloss = pow(clamp(1.0 - s / 0.95, 0.0, 1.0), 1.7);
		c = mix(k.x, k.y, gloss);
		// Black at the edge, and a grey line inside of it.
		float edge = min(min(left, right), min(top, bottom));
		c = mix(c, 0.02, smoothstep(0.026, 0.016, edge));
		float line = smoothstep(0.011, 0.004, abs(top - 0.026)) * mix(0.62, 0.36, t.x);
		line = max(line, smoothstep(0.011, 0.004, abs(left - 0.02)) * mix(0.62, 0.34, t.y));
		line = max(line, smoothstep(0.011, 0.004, abs(right - 0.026)) * mix(0.46, 0.26, t.y));
		line = max(line, smoothstep(0.011, 0.004, abs(bottom - 0.026)) * 0.17);
		c = max(c, line * smoothstep(0.012, 0.02, edge));
	}
	return c;
}

float paint(vec2 p) {
	vec2 half_size = squares * 0.5;
	// Find the tile. A turned tile goes a little into the next square.
	vec2 cell = floor(p + half_size);
	vec2 q = vec2(0.0);
	float c = cos(turn);
	float s = sin(turn);
	for (int i = 0; i < 2; i++) {
		vec2 d = p + half_size - cell - 0.5;
		q = vec2(c * d.x + s * d.y, c * d.y - s * d.x);
		cell += step(0.5, q) - step(0.5, -q);
	}
	vec2 d = p + half_size - cell - 0.5;
	q = vec2(c * d.x + s * d.y, c * d.y - s * d.x);
	if (all(greaterThanEqual(cell, vec2(0.0))) && all(lessThan(cell, squares))) {
		bool light = mod(cell.x + cell.y, 2.0) > 0.5;
		return tile(clamp(vec2(q.x + 0.5, 0.5 - q.y), 0.0, 1.0), light, region(p));
	}

	float inner = round_box(p, half_size + line_at, line_radius);
	float outer = round_box(p, half_size + edge_at, edge_radius);
	float paper = inner < 0.0 ? 0.99 : 0.976;
	float ink = max(0.8 * smoothstep(0.012, 0.006, abs(inner)), smoothstep(-0.022, -0.014, outer));
	return mix(paper, 0.04, ink);
}

// Puts the marks of the game on the brightness v of the board.
vec3 marked(float v, float pixel) {
	vec3 color = vec3(v);
	vec2 cell = floor(place + squares * 0.5);
	if (any(lessThan(cell, vec2(0.0))) || any(greaterThanEqual(cell, squares))) {
		return color;
	}
	int m = int(round(texelFetch(marks, ivec2(cell), 0).r * 255.0));
	if (m == 0) {
		return color;
	}
	const vec3 gold = vec3(1.0, 0.72, 0.22);
	const vec3 violet = vec3(0.56, 0.50, 1.0);
	const vec3 red = vec3(1.0, 0.16, 0.12);
	vec2 d = abs(place + squares * 0.5 - cell - 0.5);
	// 0 in the middle, 1 at the edge of the square.
	float side = 2.0 * max(d.x, d.y);
	float middle = length(d);
	float glow = mix(0.10, 0.60, smoothstep(0.55, 1.0, side));
	if ((m & 1) != 0) {
		color = mix(color, violet, glow * 0.8);
	}
	if ((m & 16) != 0) {
		color = mix(color, red, 0.85 * smoothstep(0.75, 0.15, middle));
	}
	if ((m & 32) != 0) {
		color = mix(color, gold, glow * 0.6);
	}
	if ((m & 2) != 0) {
		color = mix(color, gold, min(glow + 0.15, 1.0));
	}
	float soft = max(pixel, 0.004);
	if ((m & 4) != 0) {
		color = mix(color, gold * 0.35, 0.6 * smoothstep(0.155 + soft, 0.155, middle));
		color = mix(color, gold, smoothstep(0.13 + soft, 0.13, middle));
	}
	if ((m & 8) != 0) {
		color = mix(color, gold, smoothstep(0.045 + soft, 0.045, abs(middle - 0.42)));
	}
	return color;
}

vec4 mirror_at(vec2 screen) {
	vec2 at = vec2(screen.x, 1.0 - screen.y);
	vec3 c = texture(mirror, at).rgb;
	return vec4(c, has_tint ? texture(mirror_tint, at).r : c.r);
}

// The reflection at a pixel: red, strength, blue, green.
vec4 leaned(vec2 screen, vec2 window, vec2 dx, vec2 dy) {
	vec4 straight = mirror_at(screen);
	vec2 cell = floor(place + squares * 0.5);
	float det = dx.x * dy.y - dx.y * dy.x;
	if (straight.g < 0.01 || abs(det) < 1e-12) {
		return straight;
	}
	// The strength tells how high the reflected point is. The foot must not move.
	float height = mirror_height(straight.g);
	vec2 way = fract(sin(vec2(dot(cell, vec2(12.99, 78.23)), dot(cell, vec2(39.35, 11.14)))) * 43758.5) - 0.5;
	vec2 off = way * 4.0 * lean * height;
	// From squares on the board to pixels.
	vec2 pixels = vec2(off.x * dy.y - off.y * dy.x, off.y * dx.x - off.x * dx.y) / det;
	screen += clamp(pixels, vec2(-12.0), vec2(12.0)) / window;
	return mirror_at(screen);
}

// The same, spread as a rough surface does it: more for high points, and sharp at the foot.
vec4 reflected(vec2 screen, vec2 window, vec2 dx, vec2 dy) {
	vec4 centre = leaned(screen, window, dx, dy);
	// Pixels for one square: from the side that the view does not make shorter.
	float square = 1.0 / max(min(length(vec2(dx.x, dy.x)), length(vec2(dx.y, dy.y))), 1e-5);
	const int TAPS = 24;
	vec4 sum = centre;
	for (int i = 1; i < TAPS; i++) {
		float part = sqrt(float(i) / float(TAPS));
		float angle = float(i) * 2.39996;
		vec2 off = part * rough * square * vec2(cos(angle), sin(angle));
		vec4 tap = leaned(screen + off / window, window, dx, dy);
		// A point spreads only as far as its height lets it.
		sum += tap.g > 0.01 && part <= mirror_height(tap.g) ? tap : centre;
	}
	return sum / float(TAPS);
}

void fragment() {
	// Many samples in each pixel: thin lines stay smooth when far away.
	vec2 dx = dFdx(place);
	vec2 dy = dFdy(place);
	float sum = 0.0;
	for (int i = 0; i < 12; i++) {
		vec2 o = fract(vec2(0.5) + float(i) * vec2(0.7548777, 0.5698403)) - 0.5;
		sum += paint(place + dx * o.x + dy * o.y);
	}
	// The numbers are screen brightness. Godot wants linear light.
	vec4 r = reflected(SCREEN_UV, VIEWPORT_SIZE, dx, dy) * reflection;
	vec3 v = marked(sum / 12.0, length(vec2(length(dx), length(dy)))) * (1.0 - r.g) + r.rab * vec3(1.0, 0.98, 1.0);
	ALBEDO = mix(pow((v + 0.055) / 1.055, vec3(2.4)), v / 12.92, step(v, vec3(0.04045)));
}
