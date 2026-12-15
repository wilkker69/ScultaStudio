from Lua import *
import moderngl as gl, subprocess,sys
ctx=gl.create_standalone_context()
preview='still' in sys.argv
w,h=(960,540) if preview else (1280,720)
g=ctx.program(vertex_shader="""#version 330
in vec3 xyz, nor;
uniform mat3 mat;
out vec3 n, pos;out vec3 lp;
void main(){
 lp=xyz;
 pos=mat*xyz;
 n=mat*nor;
 float d=16.-pos.z;
 gl_Position=vec4(pos.x*3.04,pos.y*5.405,(d-15.)*.42*d,d);
}""",fragment_shader="""#version 330
in vec3 n,pos,lp;
uniform vec3 base,em;
uniform float metal,t,mode;
out vec4 frag;
void main(){
 vec3 N=normalize(n);
 if(N.z<0)N=-N;
 vec3 l=normalize(vec3(-.32,.87,.6));
 float spec=pow(max(dot(N,normalize(l+vec3(0,0,1))),0.),36.);
 float x=(lp.x+1.83)*.976+(lp.y+.55)*.216;
 float y=-(lp.x+1.83)*.216+(lp.y+.55)*.976;
 float f=x/7.12;
 float wave=.5+.5*sin(31.*x+21.*sin(x*3.+2.*y+t)+17.*y-2.*t);
 float band=exp(-pow(abs((x-(-3.+10.9*fract(t/6.283185)) + 1.2*y)*1.55),2.));
 float pulse=.5+.5*sin(11.*f-2.*t);
 vec3 a=base*(.19+.56*max(dot(l,N),0.)+.11*N.z);
 a+=base*metal*(.14+.71*pow(1.-N.z,2.)+.42*smoothstep(.54,.55,N.y)+.47*band)+mix(vec3(.1),base,metal)*spec*1.1;
 a+=em*(.87+.17*pulse);
 if(mode==1.) {
  a*=.34+.55*smoothstep(.22,.97,wave);
  a+=vec3(.18,.15,.58)*band*(.23+wave);
 }
 if(mode==2.)a+=base*band*.62+vec3(.14,.04,.28)*pow(1.-N.z,3.);
 if(mode==3.)a*=1.15+.67*pulse+1.1*band;
 if(mode==4.)a*=.47+.38*pulse;
 if(mode==5.)a*=1.17+.7*pulse;
 frag=vec4(a,1.);
}""")
quad="""#version 330
out vec2 uv;
void main(){uv=vec2((gl_VertexID<<1)&2,gl_VertexID&2);gl_Position=vec4(uv*2.-1.,0,1);}"""
def prog(f):
    p=ctx.program(vertex_shader=quad,fragment_shader='#version 330\nin vec2 uv;out vec4 c;\n'+f)
    return p,ctx.vertex_array(p,[])
blur,bv=prog("""
uniform sampler2D src;
uniform vec2 delta;
void main(){
 vec3 a=texture(src,uv).rgb*.227027;
 for(float i=-1.;i<2.;i+=2.){
 a+=texture(src,uv+delta*1.384615*i).rgb*.316216;
 a+=texture(src,uv+delta*3.230769*i).rgb*.070270;}
 c=vec4(a,1.);
}""")
post,pv=prog("""
uniform sampler2D src,halo,wide;
uniform float t;
float hash(vec2 p){return fract(sin(dot(p,vec2(45.31,71.943)))*53213.381);}
float noise(vec2 p){vec2 f=fract(p);p=floor(p);f=f*f*(3.-2.*f);
 return mix(mix(hash(p),hash(p+vec2(1,0)),f.x),mix(hash(p+vec2(0,1)),hash(p+1.),f.x),f.y);}
void main(){
 vec2 p=uv-.5;
 vec4 s=texture(src,uv);
 vec3 a=s.rgb;
 vec2 b=vec2(p.x*2.,p.y-.43*p.x);
 vec2 m=vec2(cos(t),sin(t));
 float f=noise(b*3.+m*.19)*.55+noise(b*8.-m*.35)*.25+noise(b*20.+m*.6)*.12+noise(b*45.-m*.43)*.08;
 float fog=exp(-3.*dot(b,b));
 vec3 bg=vec3(.00013,.00014,.0012)+vec3(.008,.006,.046)*(.05+f*f*1.3)*fog;
 for(int i=1;i<=2;i++){
   vec2 q=uv*vec2(32,18)*float(i)+m*.65;
   float r=hash(floor(q));
   bg+=vec3(.24,.20,.51)*smoothstep(.94,.999,r)*exp(-length(fract(q)-.5)*89.)*(.5+.5*sin(750.*r+t*3.));
 }
 a+=bg*(1.-s.a);
 vec3 bloom=texture(halo,uv).rgb*.26+texture(wide,uv).rgb*.37;
 float gold=smoothstep(-.66,.55,(bloom.r-bloom.b)/(.001+bloom.r+bloom.b));
 bloom*=mix(vec3(.22,.69,1.),vec3(.38,.20,.22),gold);
 a+=bloom*mix(1.,.30,s.a);
 a=1.-exp(-a*1.12);
 a=pow(a,vec3(.495));
 a+=vec3((hash(gl_FragCoord.xy)-.5)*.009);
 c=vec4(a,1.);
}""")
def make(w,h,depth=False,typ='f2'):
    tex=ctx.texture((w,h),4,dtype=typ)
    tex.repeat_x=tex.repeat_y=False
    return ctx.framebuffer([tex],ctx.depth_renderbuffer((w,h)) if depth else None)
scene=make(w*2,h*2,True)
small=[make(w//2,h//2) for _ in range(2)]
big=[make(w//7,h//7) for _ in range(2)]
final=make(w,h,False,'f1')
post['src']=0; post['halo']=1; post['wide']=2
def mesh(k,v,n,ix):
    data=np.hstack((v@rz.T-ofs,n@rz.T)).astype('f4')
    vbo=ctx.buffer(data);ibo=ctx.buffer(ix.astype('i4'))
    vao=ctx.vertex_array(g,[(vbo,'3f 3f','xyz','nor')],ibo)
    return (vao,vbo,ibo)
cache={}
def draw(k,obj):
    base,e,m,r=mats[k]
    g['base'].value=tuple(base**2.2);g['em'].value=e;g['metal'].value=m
    g['mode'].value=1. if k in ['Eclipse','Indigo','Safira'] else 2. if k in ['Ouro','Sol'] else 3. if k in ['Gelo','Luar','Aqua'] else 4. if k in ['Nebulosa','Mar'] else 5. if k=='Sakura' else 0.
    obj[0].render()
cache={k:mesh(k,*vs) for k,vs in gather(base).items()}
def frame(t):
    scene.use();scene.clear(0,0,0,0);ctx.enable(gl.DEPTH_TEST)
    g['mat'].write((R('y',.135*sin(t))@R('x',-.08+.122*sin(t+.8))@R('z',.026*cos(t))).T.astype('f4').copy())
    g['t']=t
    for k,o in cache.items():draw(k,o)
    for fn,phase in [(spirit,2*t),(petal,t)]:
        for k,vs in gather(fn,phase).items():
            obj=mesh(k,*vs);draw(k,obj)
            for x in obj:x.release()
    ctx.disable(gl.DEPTH_TEST)
    s=scene
    for level in (small,big):
        for i in range(4):
            dest=level[i%2];dest.use();s.color_attachments[0].use(0)
            blur['delta']=(1.38/dest.width,0) if i%2==0 else (0,1.38/dest.height)
            bv.render(vertices=3);s=dest
    final.use();scene.color_attachments[0].use(0);small[-1].color_attachments[0].use(1);big[-1].color_attachments[0].use(2);post['t']=t;pv.render(vertices=3)
    return final.read(components=3)
args=['ffmpeg','-loglevel','error','-y','-f','rawvideo','-vcodec','rawvideo','-pixel_format','rgb24','-video_size',f'{w}x{h}','-framerate','30','-i','-','-vf','vflip']
def render():
    opt=['-frames:v','1','Capa.png'] if preview else ['-c:v','libx264','-preset','fast','-crf','15','-pix_fmt','yuv420p','-movflags','+faststart','LuaDeIris.mp4']
    p=subprocess.Popen(args+opt,stdin=subprocess.PIPE)
    for i in range(1 if preview else 180):
        p.stdin.write(frame(i*T/180))
    p.stdin.close();assert p.wait()==0
render()
