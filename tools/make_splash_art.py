# python tools/make_splash_art.py salida.png
# En los colores de Catppuccin Mocha. Ilustración original de las muestras del splash (README, web): atardecer entre montañas con un lago y un caminante
import numpy as np, sys
from PIL import Image, ImageFilter, ImageDraw
S=2; W,H=1920*S,1280*S; rng=np.random.default_rng(11)
yy,xx=np.mgrid[0:H,0:W].astype(np.float32); u=xx/W; v=yy/H
hexc=lambda h: np.array([int(h[i:i+2],16) for i in (1,3,5)],np.float32)
def grad(t,stops):
    out=np.zeros(t.shape+(3,),np.float32)
    for (a,ca),(b,cb) in zip(stops,stops[1:]):
        k=np.clip((t-a)/(b-a),0,1)[...,None]; m=(t>=a)[...,None]; out=np.where(m,hexc(ca)*(1-k)+hexc(cb)*k,out)
    return out
hor=.63
img=grad(v/hor,[(0,'#11111b'),(.30,'#1e1e2e'),(.55,'#494769'),(.78,'#8b7fc0'),(1,'#cba6f7')])
# estrellas
n=520; sx=rng.random(n); sy=rng.random(n)**1.6*.36; st=Image.new('L',(W,H),0); d=ImageDraw.Draw(st)
for a,b,r in zip(sx,sy,rng.random(n)): q=(.6+1.7*r**4)*S; d.ellipse([a*W-q,b*H-q,a*W+q,b*H+q],fill=int(90+165*r))
img+= (255-img)*(np.array(st,np.float32)/255)[...,None]*np.clip(1-v/.40,0,1)[...,None]
# sol
cx,cy,R=.67,.455,.125; dd=np.sqrt(((u-cx)*W/H)**2+(v-cy)**2)
img+=(hexc('#b4befe')-img)*(np.exp(-np.maximum(dd-R,0)/.16)*.55)[...,None]
sun=grad(np.clip((v-cy+R)/(2*R),0,1),[(0,'#f5e0dc'),(.5,'#f5c2e7'),(1,'#cba6f7')]); k=np.clip((R-dd)*H+.5,0,1)[...,None]; img=img*(1-k)+sun*k
# nubes finas
for y0,x0,l,th in [(.36,.60,.30,.006),(.41,.80,.24,.005),(.30,.22,.30,.005),(.475,.52,.26,.004),(.20,.72,.2,.004)]:
    c=np.exp(-((v-y0-.006*np.sin(u*24+x0*9))/th)**2)*np.exp(-((u-x0)/l*1.7)**4); img+=(hexc('#cdd6f4')-img)*(c*.5)[...,None]
def ridge(base,amp,seed,rough):
    r=np.random.default_rng(seed); x=np.linspace(0,1,W); y=np.zeros(W)
    for o in range(8):
        f=2**o*1.6; a=amp/(1.85-rough)**o; pts=r.random(int(f)+3); y+=a*(np.interp(x*f,np.arange(len(pts)),pts)-.5)*2
    return base-y
last=None
for base,amp,seed,rough,c1,c2 in [(.55,.085,3,.12,'#6f6a9c','#a48fd6'),(.585,.075,8,.1,'#45475a','#6f6a9c'),(.615,.055,21,.1,'#292a3d','#45475a')]:
    y=ridge(base,amp,seed,rough); k=np.clip((v-y[None])*H+.5,0,1)*(v<=hor); t=np.clip((v-y[None])/.12,0,1)
    img=img*(1-k[...,None])+grad(t,[(0,c1),(1,c2)])*k[...,None]
# lago: reflejo ondulado
hy=int(hor*H); rows=np.arange(hy,H); depth=(rows-hy)/(H-hy); src=np.clip(hy-1-((rows-hy)*1.25).astype(int),0,H-1)
ref=img[src]; wob=(np.sin(depth*150+rng.random()*6)*9+np.sin(depth**.5*95)*14)*depth*S
idx=np.clip(np.arange(W)[None]+wob[:,None],0,W-1).astype(int); ref=np.take_along_axis(ref,idx[...,None].repeat(3,2),1)
dk=(.16+.42*depth)[:,None,None]; img[hy:]=ref*(1-dk)+hexc('#181825')*dk
gl=np.exp(-((u[hy:]-cx)/(.05+.10*depth[:,None]))**2)*(np.sin(rows[:,None]*.21/S*2+np.sin(u[hy:]*60)*2)>.55)*(1-depth[:,None]*.6); img[hy:]+=(hexc('#f5e0dc')-img[hy:])*(gl*.55)[...,None]
im=Image.fromarray(np.clip(img,0,255).astype(np.uint8)); d=ImageDraw.Draw(im)
# orilla y pinos en primer plano
dark=(13,13,21); x=np.linspace(0,1,400); shore=.90+.035*np.sin(x*5+.6)-.05*np.exp(-((x-1)/.22)**2)-.075*np.exp(-(x/.16)**2)+.006*np.sin(x*60)
d.polygon([(0,H)]+[(a*W,b*H) for a,b in zip(x,shore)]+[(W,H)],fill=dark)
def pine(px,h,seed):
    r=np.random.default_rng(seed); by=np.interp(px,x,shore)*H+20*S; hh=h*H; cxp=px*W; d.rectangle([cxp-hh*.012,by-hh*.2,cxp+hh*.012,by],fill=dark); L=int(13+h*22)
    for i in range(L):
        t=i/(L-1); y=by-hh+t*hh*.93; w=hh*(.02+.20*t)*(1+.25*(r.random()-.5)); d.polygon([(cxp,y-hh*.07),(cxp-w,y+hh*.035),(cxp-w*.45,y+hh*.015),(cxp+w*.45,y+hh*.015),(cxp+w*(.9+.2*r.random()),y+hh*.035)],fill=dark)
for i,(a,h) in enumerate([(.02,.50),(.075,.36),(.12,.44),(.165,.25),(.205,.17),(.985,.46),(.94,.33),(.90,.21),(.865,.14)]): pine(a,h,i)
# caminante
gx=.735*W; gy=np.interp(.735,x,shore)*H+3*S; q=H*.0011
d.ellipse([gx-9*q,gy-86*q,gx+9*q,gy-68*q],fill=dark); d.rounded_rectangle([gx-12*q,gy-68*q,gx+11*q,gy-30*q],8*q,fill=dark); d.rounded_rectangle([gx-24*q,gy-66*q,gx-8*q,gy-34*q],6*q,fill=dark)
d.polygon([(gx-10*q,gy-34*q),(gx-2*q,gy-34*q),(gx-8*q,gy),(gx-16*q,gy)],fill=dark); d.polygon([(gx+1*q,gy-34*q),(gx+10*q,gy-34*q),(gx+14*q,gy),(gx+6*q,gy)],fill=dark); d.line([gx+20*q,gy-60*q,gx+24*q,gy],fill=dark,width=int(3*q)); d.line([gx+8*q,gy-60*q,gx+21*q,gy-46*q],fill=dark,width=int(6*q))
im=im.resize((W//S,H//S),Image.LANCZOS); a=np.array(im,np.float32)+(rng.random((H//S,W//S,1))-.5)*2; Image.fromarray(np.clip(a,0,255).astype(np.uint8)).save(sys.argv[1])
