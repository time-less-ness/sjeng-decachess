// For all that the mirror camera sees. The green channel of its picture has the strength of the
// reflection (0: nothing there). Red and blue are multiplied by the strength. The pieces of the
// game have almost no colour, so their green is the same as red. For pieces with other colours
// there is a second picture, which has green in the red channel.

vec3 to_linear(vec3 c) {
	return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(0.04045, c));
}

// The board is a little rough: a reflection fades with the height of the point.
// The strength at the foot of a piece is from the old pictures.
const float MIRROR_FOOT = 0.70;
const float MIRROR_TOP = 0.05;
const float MIRROR_CURVE = 0.8;

// at: 0 at the foot of a piece, 1 at its top.
float mirror_strength(float at) {
	return mix(MIRROR_FOOT, MIRROR_TOP, pow(clamp((at - 0.1) / 0.9, 0.0, 1.0), MIRROR_CURVE));
}

// The other way round: the height from the strength.
float mirror_height(float strength) {
	float x = clamp((MIRROR_FOOT - strength) / (MIRROR_FOOT - MIRROR_TOP), 0.0, 1.0);
	return pow(x, 1.0 / MIRROR_CURVE);
}

vec3 mirror_code(vec3 color, float at) {
	float strength = mirror_strength(at);
	return vec3(color.r * strength, strength, color.b * strength);
}
