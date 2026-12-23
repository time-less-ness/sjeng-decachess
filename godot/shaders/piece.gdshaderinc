// The paint of a piece. White: soft, with one bright spot. Black: gloss with two lamps.
// The lamps turn with the camera but keep their height. The numbers come from the
// ball heads of the old pawns.
#include "res://shaders/mirror.gdshaderinc"

// UV.x: distance to the nearest ink line. UV.y: 0 at the foot, 1 at the top.
uniform bool black = false;
// Half the width of an ink line, in squares.
uniform float ink_width = 0.004;

varying vec3 normal;
varying vec3 to_eye;

void vertex() {
	normal = mat3(MODEL_MATRIX) * NORMAL;
	to_eye = CAMERA_POSITION_WORLD - (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

// azimuth 0: toward the viewer, positive: to the right.
vec3 lamp(float azimuth, float height) {
	return vec3(sin(azimuth) * cos(height), sin(height), cos(azimuth) * cos(height));
}

void fragment() {
	// x: right on the screen, y: up, z: level, toward the viewer.
	vec3 right = INV_VIEW_MATRIX[0].xyz;
	vec3 up = vec3(0.0, 1.0, 0.0);
	vec3 world = normalize(normal);
	vec3 n = vec3(dot(world, right), world.y, dot(world, cross(right, up)));
#ifdef MIRROR
	// Seen from below, all is dark. The old reflections have the lamps in them: as if there
	// was a second pair under the board.
	n.y = -n.y;
#endif
	float facing = clamp(dot(world, normalize(to_eye)), 0.0, 1.0);

	vec3 color;
	if (black) {
		float left = smoothstep(0.745, 0.86, dot(n, lamp(-0.89, 0.779)));
		float b = dot(n, lamp(0.619, 0.60));
		float second = smoothstep(0.735, 0.83, b) * (0.88 + 1.7 * (b - 1.0));
		color = max(left * vec3(0.85), second * vec3(1.03, 0.98, 1.12));
	} else {
		float body = 0.626 + 0.212 * dot(n, lamp(-0.013, 0.811)) - 0.171 * pow(1.0 - facing, 2.0);
		float spot = smoothstep(0.763, 0.967, dot(n, lamp(-0.931, 0.808)));
		color = mix(body * vec3(1.0, 1.003, 1.05), vec3(0.93, 0.933, 0.98), spot);
	}
	float soft = max(fwidth(UV.x), 0.0005);
	// Below 0 is in a mouth: all dark on a black piece, only a line at the edge on a white one.
	float away = black ? UV.x : abs(UV.x);
	float ink = 1.0 - smoothstep(ink_width - soft * 0.5, ink_width + soft, away);
	color = mix(color, vec3(black ? 0.0 : 0.2), ink * (black ? 1.0 : 0.85));
	color = clamp(color, 0.0, 1.0);
#ifdef MIRROR
	color = mirror_code(color, UV.y);
#endif
	ALBEDO = to_linear(color);
}
