#version 330

#define MAX_LIGHTS 4
#define LIGHT_DIRECTIONAL 0
#define LIGHT_POINT 1

in vec3 fragPosition;
in vec2 fragTexCoord;
in vec4 fragColor;
in vec3 fragNormal;

uniform sampler2D texture0;
uniform vec4 colDiffuse;

uniform vec3 viewPos;
uniform vec4 ambientColor;

uniform int lightCount;
uniform int lightType[MAX_LIGHTS];
uniform vec3 lightPos[MAX_LIGHTS];
uniform vec3 lightDir[MAX_LIGHTS];
uniform vec4 lightColor[MAX_LIGHTS];
uniform float lightIntensity[MAX_LIGHTS];

uniform int fogEnabled;
uniform vec4 fogColor;
uniform float fogStart;
uniform float fogEnd;
uniform float fogDensity;

out vec4 finalColor;

void main()
{
    vec4 texel = texture(texture0, fragTexCoord);
    vec4 baseColor = texel * colDiffuse * fragColor;
    if (baseColor.a < 0.01) discard;

    vec3 normal = normalize(fragNormal);
    vec3 viewDir = normalize(viewPos - fragPosition);
    vec3 lit = ambientColor.rgb * ambientColor.a;

    for (int i = 0; i < MAX_LIGHTS; i++) {
        if (i >= lightCount) break;
        vec3 L;
        float atten = 1.0;
        if (lightType[i] == LIGHT_DIRECTIONAL) {
            L = normalize(-lightDir[i]);
        } else {
            vec3 toLight = lightPos[i] - fragPosition;
            float dist = length(toLight);
            L = toLight / max(dist, 0.0001);
            atten = 1.0 / (1.0 + 0.09 * dist + 0.032 * dist * dist);
        }
        float diff = max(dot(normal, L), 0.0);
        vec3 halfVec = normalize(L + viewDir);
        float spec = pow(max(dot(normal, halfVec), 0.0), 24.0) * 0.25;
        lit += (diff + spec) * lightColor[i].rgb * lightIntensity[i] * atten;
    }

    vec3 rgb = baseColor.rgb * clamp(lit, 0.0, 2.0);

    if (fogEnabled != 0) {
        float dist = length(viewPos - fragPosition);
        float factor = 0.0;
        if (fogEnd > fogStart) {
            factor = clamp((dist - fogStart) / (fogEnd - fogStart), 0.0, 1.0);
        } else {
            factor = 1.0 - exp(-dist * fogDensity);
        }
        rgb = mix(rgb, fogColor.rgb, clamp(factor, 0.0, 1.0));
    }

    finalColor = vec4(rgb, baseColor.a);
}
