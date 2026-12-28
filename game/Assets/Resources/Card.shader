// A card: its picture with rounded corners, and a coloured outline when it matters.
Shader "Mtg/Card"
{
    Properties
    {
        _MainTex ("Picture", 2D) = "white" {}
        _Tint ("Tint", Color) = (1,1,1,1)
        _Edge ("Outline, none when transparent", Color) = (0,0,0,0)
    }
    SubShader
    {
        Tags { "RenderType"="TransparentCutout" "Queue"="AlphaTest" }
        Pass
        {
            CGPROGRAM
            #pragma vertex vert
            #pragma fragment frag
            #include "UnityCG.cginc"

            sampler2D _MainTex;
            fixed4 _Tint, _Edge;

            struct v2f { float4 pos : SV_POSITION; float2 uv : TEXCOORD0; };

            v2f vert (appdata_img v)
            {
                v2f o;
                o.pos = UnityObjectToClipPos(v.vertex);
                o.uv = v.texcoord;
                return o;
            }

            fixed4 frag (v2f i) : SV_Target
            {
                const float radius = 0.045;
                float2 q = abs((i.uv - 0.5) * float2(1, 1.4)) - float2(0.5, 0.7) + radius;
                float d = length(max(q, 0)) + min(max(q.x, q.y), 0) - radius;
                clip(-d);
                fixed4 c = tex2D(_MainTex, i.uv) * _Tint;
                return _Edge.a > 0 && d > -0.05 ? _Edge : c;
            }
            ENDCG
        }
    }
}
