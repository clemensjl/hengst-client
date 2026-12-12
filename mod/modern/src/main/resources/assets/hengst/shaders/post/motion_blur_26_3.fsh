#version 330
#extension GL_ARB_separate_shader_objects : require

// Hengst motion blur (feature 28), 26.3 syntax: the new frame mixed with the previous mixed frame. A previous target
// that was just created is cleared to alpha 0; then the new frame passes unchanged.

uniform sampler2D InSampler;
uniform sampler2D PreviousSampler;

layout(location = 0) in vec2 texCoord;

layout(std140) uniform MotionBlurConfig {
    float Blend;
};

layout(location = 0) out vec4 fragColor;

void main() {
    vec4 current = texture(InSampler, texCoord);
    vec4 previous = texture(PreviousSampler, texCoord);
    float share = Blend * previous.a;
    fragColor = vec4(mix(current.rgb, previous.rgb, share), 1.0);
}
