from pathlib import Path
import numpy as np, json, struct, copy, math
from numpy import sin, cos, pi
from scipy.spatial.transform import Rotation
from collections import defaultdict
home=Path(__file__).resolve().parent
T=2*pi
def vec(x,y,z): return np.stack(np.broadcast_arrays(x,y,z),axis=-1)
def unit(v): return v/np.maximum(np.linalg.norm(v,axis=-1,keepdims=True),1e-9)
def R(s,a): return Rotation.from_euler(s,a).as_matrix()
rz=R('z',.218)
cam=R('y',.72)@R('x',-.42)
ofs=np.array([1.83,.55,0.])
def world(p): return (np.array(p)@rz.T-ofs)@cam.T+[0,5,0]
mats={}
def mat(name,color,em=(0,0,0),metal=.05,rough=.35):
    mats[name]=(np.array(list(bytes.fromhex(color)))/255.,em,metal,rough)
mat('Ouro','eb9a37',(.12,.044,.006),.83,.24)
mat('Sol','ffe094',(.27,.125,.023),.62,.22)
mat('Bronze','6f3519',(.04,.008,0),.76)
mat('Noite','191334',(0.004,.001,.018),.42)
mat('Seda','461451',(.028,.001,.022),.32)
mat('Tranca','271234',(.007,.001,.016),.12)
mat('Ametista','9734e8',(.16,.003,.42),.45,.14)
mat('Lavanda','e9a3ff',(.19,.061,.35))
mat('Carmesim','a50b35',(.128,.003,.015))
mat('Rosa','ff659c',(.72,.075,.25))
mat('Sakura','ffb5ee',(1,.32,.6))
mat('Eclipse','11144a',(.002,.003,.056),.72,.2)
mat('Indigo','36249e',(.026,.016,.22),.64,.2)
mat('Safira','4940fa',(.033,.045,.58),.42)
mat('Gelo','72ddff',(.012,.53,1))
mat('Luar','f4faff',(.88,1,1))
mat('Aqua','22dbea',(.009,.6,.91))
mat('Mar','05799e',(.002,.18,.34))
mat('Nebulosa','8736fa',(.185,.018,.52))
mat('Rastro','dca5ff',(.52,.23,1))
buf=defaultdict(list)
def grid(k,p):
    w,h=p.shape[:2]
    a=(np.arange(w-1)[:,None]*h+np.arange(h-1)).reshape(-1)
    ix=np.stack([a,a+h,a+1,a+1,a+h,a+h+1],axis=-1).reshape(-1,3)
    buf[k].append((p.reshape(-1,3),ix))
def tube(k,p,r,n=8,flat=1):
    d=unit(np.gradient(p,axis=0))
    a=unit(np.cross([0,0,1],d))
    b=np.cross(d,a)
    t=np.linspace(0,T,n+1)[None,:,None]
    grid(k,p[:,None]+np.asarray(r).reshape(-1,1,1)*(a[:,None]*cos(t)+b[:,None]*sin(t)*flat))
def orb(k,o,sz,angle=0,n=12):
    u=np.linspace(0,pi,n//2+1)[:,None];v=np.linspace(0,T,n+1)[None,:]
    grid(k,np.array(o)+(vec(sin(u)*cos(v),sin(u)*sin(v),cos(u))*sz)@R('z',angle).T)
def line(k,a,b,r,n=12): tube(k,np.array([a,b]),r,n)
def ring(k,o,rad,w,a=0,b=T):
    u=np.linspace(a,b,80)
    tube(k,o+vec(rad*cos(u),rad*sin(u),0),w)
def blossom(x,y,z,r):
    for a in np.arange(5)*T/5+.2:
        orb('Sol',[x+.56*r*cos(a),y+.56*r*sin(a),z],[.55*r,.29*r,.012],a,8)
    orb('Rosa',[x,y,z+.015],r*.21,n=8)
def blade(t): return .87*t**3+.28*t**9
def width(t): return .20*(1-.16*t)*np.maximum(1-t**17,0)**.78
def ham(t): return -.47+.145*sin(t*64)+.09*sin(t*113+.7)+.038*sin(233*t)
def bp(t,y,z):return vec(7.12*t,blade(t)+width(t)*y,width(t)*z)
def base():
    t=np.linspace(0,1,249)
    for side in [-1,1]:
        last=(-1.,0.)
        for k,y,z in [('Luar',-.934,.06),('Gelo',ham(t)-.13,.19),('Luar',ham(t),.2),('Safira',ham(t)+.14,.24),('Indigo',ham(t)*.55+.22,.32),('Eclipse',.87,.21),('Rastro',.94,.18),('Luar',1.,.0)]:
            grid(k,np.stack([bp(t,last[0],last[1]*side),bp(t,y,z*side)],1))
            last=(y,z)
        for j in range(8):
            a=np.linspace(.04+j*.11,.135+j*.11,40)
            tube('Gelo',bp(a,ham(a)+.21+.14*sin(52*a),.29*side),.004*sin(np.linspace(0,pi,len(a))),4)
    rng=np.random.default_rng(156)
    for t in rng.uniform(.045,.965,84):
        orb('Rastro' if t<.6 else 'Gelo',bp(t,rng.uniform(-.05,.78),.345),rng.uniform(.002,.009),n=6)
    for k,x1,x2,r in [('Noite',-2.51,.04,.18),('Lavanda',-2.30,-.55,.201),('Ouro',-2.55,-2.29,.228),('Ouro',-.56,-.37,.221),('Noite',-.37,.11,.20),('Ouro',.13,.29,.215)]:
        line(k,[x1,0,0],[x2,0,0],r,24)
    for x in [-2.55,-2.51,-2.32,-.56,-.52,-.38,.12,.15,.28]:
        line('Sol',[x,0,0],[x+.019,0,0],.233,24)
    for j in range(8):
        x=-2.25+j*.218
        for d in [-1,1]:
            u=np.linspace(-pi/2,pi/2,22)[:,None]
            v=np.linspace(-1,1,6)[None,:]
            r=.224+.008*(1-v*v)+.009*d*cos(2*u)
            for s in [1,-1]:
                grid('Tranca' if d==1 else 'Seda',vec(x+.109+d*.129*sin(u)+.058*v,r*sin(u),s*r*cos(u)))
        orb('Sol',[x,0,.216],[.023,.035,.009],n=6)
    for x in [-2.425,-.46]:blossom(x,0,.24,.079)
    for s in [1,-1]:
        ring('Ouro',[0,0,.005*s],.586,.04,-1.41,6.93)
        ring('Sol',[0,0,.05*s],.603,.012)
        ring('Bronze',[0,0,.03*s],.556,.012)
        u=np.linspace(1.25,4.87,80)
        tube('Ouro',vec(.43*cos(u),.484*sin(u),.09*s),.114*sin(np.linspace(0,pi,80))**.83+.002,10,.53)
        tube('Sol',vec(.43*cos(u),.484*sin(u),.149*s),.014*sin(np.linspace(0,pi,80)),5)
        for a in np.linspace(0,T,9)[:-1]+.1:
            line('Bronze',[.13*cos(a),.13*sin(a),.048*s],[.58*cos(a),.58*sin(a),.048*s],.017)
            blossom(.455*cos(a),.455*sin(a),.164*s,.068)
        for r,z in [(.176,.201),(.147,.232)]:ring('Sol',[0,0,z*s],r,.024)
        orb('Ametista',[0,0,.222*s],[.151,.151,.104],n=10)
        orb('Rastro',[-.046,.048,.315*s],[.029,.019,.009],.5,n=8)
    ring('Nebulosa',[0,0,-.09],.658,.007)
    ring('Rastro',[0,0,-.09],.681,.004,1.15,3.24)
    ring('Ouro',[-2.46,-.114,.23],.078,.022)
    for j in [-1,1]:
        u=np.linspace(0,1,32)
        tube('Carmesim',vec(-2.46+j*.068*sin(6.28*u)-.038*u,-.14-.45*u,.25+.034*cos(6.28*u)),.023)
    orb('Sol',[-2.498,-.59,.25],.072)
    for i in range(27):
        u=np.linspace(0,1,20);f=(i-13)/13
        tube(['Carmesim','Carmesim','Seda','Rosa'][i%4],vec(-2.5+.24*u**1.4+f*(.036+.156*u)+.026*sin(6*u+2*f),-.64-u*(.45+.128*cos(f*4+i)),.25+.07*sin(i)*u),(.004 if i%4==3 else .016)*(1-u**5),5)
def spirit(t):
    for j in [0,1,2]:
        s=np.linspace(0,1,144)
        a=.018+.933*s
        w=.016+.036*(.5+.5*sin(19*s-t+j*.7))
        p=vec(7.12*a,blade(a)+.27+.12*sin(15*s-t*.3+j*.23+sin(t)*.3)+.074*s+.019*j,.056+.092*sin(s*13-t))
        p[:,1]+=.035*sin(t+12*s)
        p[:,1]+=.12*(sin(15*s+j*.23+sin(t)*.3)-sin(15*s-t*.3+j*.23+sin(t)*.3))
        tube(['Mar','Aqua','Gelo'][j],p,w*sin(pi*s)**.45*[.76,.5,.17][j],5,.4)
    for i,x in enumerate([.145,.457,.81]):
        ph=t+i*2.12
        y=blade(x)+.32+.11*sin(15*(x-.018)/.933+.22+sin(t)*.3)
        s=np.linspace(0,1,48)
        for j,(k,scale,width_,offset) in enumerate([('Mar',1.,.104,0),('Aqua',.90,.084,.008),('Gelo',.58,.055,-.014),('Luar',.385,.033,-.015),('Aqua',.68,.022,-.096),('Gelo',.76,.013,.096)]):
            h=s*scale
            p=vec(7.12*x+.34*h**1.6+.094*sin(9*h-1.1*sin(ph)-.9)*h**.5+offset*sin(pi*s)**.51,y+h*(.695+.107*sin(ph)),.114+j*.024+.032*sin(s*7+ph))
            tube(k,p,width_*sin(pi*s)**.66*(1.32-s)*(.88+.16*cos(ph+5*h)),5,.36)
        orb('Luar',[x*7.12+.005,y+.123,.265],.047+.011*sin(ph),n=8)
    for j in range(3):
        a=np.linspace(0,1,168)
        u=a*T*.85+t+.041*j
        p=vec(3.28+3.11*cos(u),.38+.49*cos(u)+.67*sin(u)+.19*sin(3*u+t),.6*sin(u)+.095*cos(2*u))
        tube(['Nebulosa','Rastro','Nebulosa'][j],p,(.012 if j==0 else .005)*sin(pi*a)**1.6,5)
    for j in range(3):
        a=(t/T+j/3)%1
        st=np.linspace(-.055,.055,22)
        b=(.06+a*.87+st)
        tube('Luar',bp(b,ham(b),.39),.023*sin(pi*a)**2*sin(np.linspace(0,pi,22)),6)
def petal(t):
    rng=np.random.default_rng(742)
    for i in range(11):
        f=t+rng.uniform(0,T)
        pos=[rng.uniform(-1.5,6.9)+.37*cos(f),rng.uniform(-.97,1.57)+.36*sin(f),rng.uniform(-.64,.66)+.23*cos(f)]
        s=np.linspace(0,1,10)[:,None];a=np.linspace(-1,1,5)[None,:]
        p=vec((s-.5)*.192-.023*(1-abs(a))*s**4,.041*a*sin(s*pi)**.65,.02*(a*a+s*s))
        grid('Sakura' if i%3 else 'Rosa',pos+p@(R('z',.26+.6*sin(f))@R('x',f)).T)
def gather(fn,*args):
    buf.clear(); fn(*args)
    out={}
    for k,arr in buf.items():
        v=[];ix=[];off=0
        for p,i in arr:
            v.append(p);ix.append(i+off);off+=len(p)
        v=np.concatenate(v);ix=np.concatenate(ix)
        normals=np.zeros_like(v)
        tri=v[ix];norm=unit(np.cross(tri[:,1]-tri[:,0],tri[:,2]-tri[:,0]))
        for j in range(3):np.add.at(normals,ix[:,j],norm)
        normals[abs(normals).sum(1)<1e-7]=[0,0,1]
        out[k]=(v,unit(normals),ix)
    return out

def build():
    groups=[('Lua', [gather(base)],0),('Fogo', [gather(spirit,i*T/16) for i in range(16)],3),('Petalas',[gather(petal,i*T/16) for i in range(16)],6)]
    doc=dict(asset=dict(version='2.0',generator='Lua de Iris'),scene=0,scenes=[dict(nodes=[])],nodes=[],meshes=[],materials=[],buffers=[],bufferViews=[],accessors=[])
    binary=bytearray()
    def acc(v,tp='VEC3',index=False):
        a=np.ascontiguousarray(v,dtype='<u4' if index else '<f4')
        d=dict(bufferView=len(doc['bufferViews']),componentType=5125 if index else 5126,type=tp,count=len(a),min=np.atleast_1d(a.min(axis=0)).tolist(),max=np.atleast_1d(a.max(axis=0)).tolist())
        doc['bufferViews'].append(dict(buffer=0,byteOffset=len(binary),byteLength=a.nbytes))
        binary.extend(a.tobytes())
        doc['accessors'].append(d)
        return len(doc['accessors'])-1
    for k,(c,e,m,r) in mats.items():
        doc['materials'].append(dict(name=k,pbrMetallicRoughness=dict(baseColorFactor=[*(c**2.2),1],metallicFactor=m,roughnessFactor=r),emissiveFactor=list(e),doubleSided=True))
    samplers=[];channels=[]
    for name,arr,duration in groups:
        if duration:
            count=len(arr)
            weights=np.eye(count)[np.arange(count*int(6/duration)+1)%count,1:]
            samplers.append(dict(input=acc(np.linspace(0,6,len(weights)),'SCALAR'),output=acc(weights.flatten(),'SCALAR'),interpolation='LINEAR'))
        for k,(p,n,idx) in arr[0].items():
            prim=dict(indices=acc(idx.flatten(),'SCALAR',True),material=list(mats).index(k),attributes=dict(POSITION=acc(world(p)),NORMAL=acc(n@rz.T@cam.T)))
            nn=len(doc['nodes'])
            mesh=dict(name=name+' '+k,primitives=[prim])
            if duration:
                prim['targets']=[dict(POSITION=acc((q[k][0]-p)@rz.T@cam.T)) for q in arr[1:]]
                mesh['weights']=[0.]*(count-1)
                channels.append(dict(sampler=len(samplers)-1,target=dict(node=nn,path='weights')))
            doc['nodes'].append(dict(name=mesh['name'],mesh=nn))
            doc['scenes'][0]['nodes'].append(nn);doc['meshes'].append(mesh)
    doc['animations']=[dict(name='Mare lunar',samplers=samplers,channels=channels)]
    doc['buffers']=[dict(byteLength=len(binary))]
    js=json.dumps(doc,separators=(',',':'),allow_nan=False).encode()
    js+=b' '*(-len(js)%4)
    (home/'LuaDeIris.glb').write_bytes(struct.pack('<4sIIII',b'glTF',2,28+len(js)+len(binary),len(js),0x4e4f534a)+js+struct.pack('<II',len(binary),0x004E4942)+binary)
    print(len(doc['meshes']),len(binary))
def vfx():
    d=json.loads((home.parent/'demo01_vacasaturno_cosmic.scultafx').read_text(encoding='utf8'))
    d.update(name='Lua de Iris',target_model_hint='LuaDeIris.glb')
    d['post'].update(bloom_intensity=.23,bloom_threshold=1.03,exposure=.91,saturation=1.08,chromatic_aberration=0.,vignette_intensity=.22)
    f=d['effects'][0];src=f['emitters'][0]
    d['effects']=[]
    for i,x in enumerate([.145,.457,.81,0,.56]):
        a=copy.deepcopy(f)
        a.update(id=i+1,name=['Fogo lunar I','Fogo lunar II','Fogo lunar III','Halo da ametista','Poeira de sakura'][i],global_scale=1.,intensity=1.,trails=[],seed=109+17*i)
        a['timeline'].update(duration=6.,intensity_keys=[dict(time=float(j),intensity=1.,rate_multiplier=float(.92+.50*sin(j*T/3+i*2.12))) for j in range(7)])
        a['emitters']=[]
        for j in range(2 if i<3 else 1):
            e=copy.deepcopy(src)
            glow=(j==1 or i==3)
            pos=[7.12*x,blade(x)+.46,.19] if i<3 else ([0,0,.345] if i==3 else [3.15,.48,-.1])
            e.update(name='Halo' if glow else 'Fagulhas' if i<3 else 'Petalas ao vento',shape={'Sphere':dict(radius=.035 if glow else .066,shell_only=False)} if i<4 else {'Spline':{'points':[(world(bp(u,1.,0))-world(pos)).tolist() for u in np.linspace(.05,.94,11)]}},local_offset=world(pos).tolist(),spawn_rate=(6 if glow else 8 if i<3 else 4),max_particles=46,lifetime=[.36,.68] if i<4 else [1.2,2.1],velocity_dir=(cam@[.26,.86,.06]).tolist(),speed=[.0,.025] if glow else [.38,.82],radial_speed=0.,gravity=[0.,0.,0.],acceleration=[0.,0.,0.],turbulence_strength=.01 if glow else .082,curl_noise_strength=0.,vortex_strength=0.,vortex_pull=0.,size_range=[.36,.5] if glow else [.026,.054] if i<3 else [.044,.095])
            c=[.01,.8,1.] if i<3 else [.55,.058,1.] if i==3 else [1.,.12,.53]
            e['material'].update(texture='SoftGlow' if glow else 'AnimeSpark' if i<3 else 'Leaf',emissive_hdr=.52 if glow else 1.52,soft_particle_fade=.03,depth_fade_distance=.03,color_primary=c+[1],color_secondary=c+[1],rim_strength=0.)
            for st in e['color_over_life']['stops']: st['color']=c+[st['color'][3]*(.56 if glow else 1.)]
            a['emitters'].append(e)
        d['effects'].append(a)
    (home/'LuaDeIris.scultafx').write_text(json.dumps(d,ensure_ascii=False,indent=2),encoding='utf8')
if __name__=='__main__': build();vfx()
