#version 330

#define MAX_LIGHTS_2D 16

in vec2 fragTexCoord;
in vec4 fragColor;

uniform sampler2D texture0;
uniform vec2 resolution;
uniform vec4 ambientColor;
uniform int lightCount;
uniform vec2 lightPos[MAX_LIGHTS_2D];
uniform float lightRadius[MAX_LIGHTS_2D];
uniform vec4 lightColor[MAX_LIGHTS_2D];
uniform float lightIntensity[MAX_LIGHTS_2D];

out vec4 finalColor;

void main()
{
    vec4 base = texture(texture0, fragTexCoord);
    vec2 res = max(resolution, vec2(1.0));
    vec2 pixelPos = vec2(fragTexCoord.x, 1.0 - fragTexCoord.y) * res;

    vec3 lightAccum = ambientColor.rgb;
    for (int i = 0; i < MAX_LIGHTS_2D; i++) {
        if (i >= lightCount) break;
        float r = max(lightRadius[i], 1.0);
        float d = distance(pixelPos, lightPos[i]);
        float atten = clamp(1.0 - (d / r), 0.0, 1.0);
        atten = atten * atten;
        lightAccum += lightColor[i].rgb * lightIntensity[i] * atten;
    }

    finalColor = vec4(base.rgb * clamp(lightAccum, 0.0, 2.0), base.a);
}
