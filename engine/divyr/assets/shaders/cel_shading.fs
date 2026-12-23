#version 330

in vec2 fragTexCoord;
in vec4 fragColor;

uniform sampler2D texture0;
uniform vec2 resolution;
uniform float bands;
uniform float outlineStrength;

out vec4 finalColor;

void main()
{
    vec2 texel = 1.0 / max(resolution, vec2(1.0));
    vec4 base = texture(texture0, fragTexCoord);
    float steps = bands > 1.0 ? bands : 4.0;
    float edgeStr = outlineStrength > 0.0 ? outlineStrength : 0.65;

    vec3 quant = floor(base.rgb * steps + 0.5) / steps;

    float lC = dot(base.rgb, vec3(0.299, 0.587, 0.114));
    float lR = dot(texture(texture0, fragTexCoord + vec2(texel.x, 0.0)).rgb, vec3(0.299, 0.587, 0.114));
    float lU = dot(texture(texture0, fragTexCoord + vec2(0.0, texel.y)).rgb, vec3(0.299, 0.587, 0.114));
    float edge = clamp((abs(lC - lR) + abs(lC - lU)) * 4.0, 0.0, 1.0);
    float outline = step(0.35, edge) * edgeStr;

    finalColor = vec4(mix(quant, vec3(0.05), outline), base.a);
}
