import os,json,shutil
from PIL import Image,ImageDraw,ImageOps

ENGINES=['/home/hatch/workspace/engine-standing','/home/hatch/workspace/engine-final']
BG=['moonlit-keep','forest-sanctuary','winter-pass','harvest-moon','blue-hour','floating-islands-balloon-sky']

# Parametric outfit shapes: polygons in unit space (x 0..1 across torso, y 0..1 neck..hem)
# shape params: width (shoulder half-width), length (hem y), flare (hem half-width)
OUTFITS={
 'hoodie':   dict(width=.34,length=.72,flare=.36,hood=True, pocket=True),
 'jacket':   dict(width=.36,length=.78,flare=.34,collar=True,zipper=True),
 'dress':    dict(width=.26,length=1.25,flare=.55,belt=True),
 'robe':     dict(width=.32,length=1.30,flare=.48,collar=True,belt=True),
 'armor':    dict(width=.42,length=.70,flare=.38,plates=True,pauldrons=True),
 'suit':     dict(width=.34,length=.82,flare=.33,collar=True,buttons=True),
}
def outfit_polys(name,p):
    w,l,f=p['width'],p['length'],p['flare']; cx=.5
    body=[(cx-w,0),(cx+w,0),(cx+f,l),(cx-f,l)]
    polys=[('primary',body)]
    if p.get('hood'): polys.append(('secondary',[(cx-.22,-.16),(cx+.22,-.16),(cx+.28,.06),(cx-.28,.06)]))
    if p.get('collar'): polys.append(('secondary',[(cx-.16,-.05),(cx,.16),(cx+.16,-.05),(cx+.20,.02),(cx,.24),(cx-.20,.02)]))
    if p.get('belt'): polys.append(('accent',[(cx-f*.82,l*.45),(cx+f*.82,l*.45),(cx+f*.86,l*.45+.07),(cx-f*.86,l*.45+.07)]))
    if p.get('pocket'): polys.append(('secondary',[(cx-.18,l-.22),(cx+.18,l-.22),(cx+.14,l-.02),(cx-.14,l-.02)]))
    if p.get('plates'):
        for i in range(3):
            y=.08+i*.2; polys.append(('secondary',[(cx-w+.04,y),(cx+w-.04,y),(cx+w-.07,y+.15),(cx-w+.07,y+.15)]))
    if p.get('pauldrons'):
        polys.append(('accent',[(cx-w-.14,-.04),(cx-w+.06,-.10),(cx-w+.02,.18),(cx-w-.16,.14)]))
        polys.append(('accent',[(cx+w-.06,-.10),(cx+w+.14,-.04),(cx+w+.16,.14),(cx+w-.02,.18)]))
    return polys

def outfit_svg(name,primary='#2244aa',secondary='#16224d',accent='#38b6ff',scale=1.0,width=None,length=None,flare=None):
    p=dict(OUTFITS[name])
    if width: p['width']=width
    if length: p['length']=length
    if flare: p['flare']=flare
    cols={'primary':primary,'secondary':secondary,'accent':accent}
    W,H=600,int(700*max(1,p['length']))
    els=[]
    for kind,poly in outfit_polys(name,p):
        pts=' '.join(f"{x*W*scale:.0f},{(y+.2)*500*scale:.0f}" for x,y in poly)
        els.append(f'<polygon points="{pts}" fill="{cols[kind]}" stroke="#0b1026" stroke-width="6" stroke-linejoin="round"/>')
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="{int(W*scale)}" height="{int(H*scale)}" viewBox="0 0 {int(W*scale)} {int(H*scale)}">\n'+'\n'.join(els)+'\n</svg>\n'

def draw_outfit(img,name,cx,neck_y,torso_w,primary,secondary,accent,scale=1.0,**shape):
    p=dict(OUTFITS[name]); p.update({k:v for k,v in shape.items() if v})
    cols={'primary':primary,'secondary':secondary,'accent':accent}
    d=ImageDraw.Draw(img,'RGBA'); unit=torso_w*scale
    for kind,poly in outfit_polys(name,p):
        pts=[(cx+(x-.5)*2*unit, neck_y+y*unit*1.6) for x,y in poly]
        d.polygon(pts,fill=cols[kind]+(235,),outline=(11,16,38,255),width=max(3,int(unit*.02)))

def load_model(engine,name):
    base=os.path.join(engine,'assets2d/models',name)
    meta=json.load(open(os.path.join(base,'model.json')))
    parts=sorted(meta['parts'],key=lambda x:x.get('z',0))
    canvas=tuple(meta['canvas']) if isinstance(meta['canvas'],(list,tuple)) else (meta['canvas']['width'],meta['canvas']['height'])
    img=Image.new('RGBA',canvas,(0,0,0,0))
    for part in parts:
        if part.get('empty'): continue
        f=os.path.join(base,'parts',part['file']) if not part['file'].startswith('parts/') else os.path.join(base,part['file'])
        if os.path.exists(f): img.alpha_composite(Image.open(f).convert('RGBA').resize(canvas))
    return img,meta

def render(engine,bg,outfit,model='blue-duelist',primary=(34,68,170),secondary=(22,34,77),accent=(56,182,255),bg_tint=None,model_scale=1.0,outfit_scale=1.0,pose=None,**shape):
    # fitted: garment built from the model's body parts, worn in z-order (see render_fitted)
    if outfit_scale!=1.0: shape['width']=(shape.get('width') or 1.0)*outfit_scale
    return render_fitted(engine,bg,outfit,model,primary,secondary,accent,bg_tint,model_scale,pose=pose,**shape)

# --- Neon style + black-base recolor (added 2026-12-26) ---
# Outfits duelist-blue-outfit-black.png / duelist-red-outfit-black.png are black/grayscale
# bases extracted from the blue/red drawings; tint() recolors them any color.
# Backgrounds in assets2d/backgrounds/ are neon-stylized (dark navy, saturated, glowing
# edge rim); originals kept in backgrounds/original/. neonize_bg() restyles any new bg.
try:
    import numpy as _np
    from PIL import ImageFilter as _IF, ImageEnhance as _IE, ImageChops as _IC
    def tint_outfit(img,color):
        a=_np.array(img.convert('RGBA')).astype(_np.float32); lum=a[...,0]/110.0
        out=_np.zeros_like(a)
        for i,c in enumerate(color): out[...,i]=_np.clip(c*(0.25+0.95*lum),0,255)
        out[...,3]=a[...,3]; return Image.fromarray(out.astype(_np.uint8),'RGBA')
    def neonize_bg(img,rim=(56,182,255)):
        b=img.convert('RGB'); b=_IE.Brightness(b).enhance(0.55); b=_IE.Color(b).enhance(1.5); b=_IE.Contrast(b).enhance(1.25)
        navy=Image.new('RGB',b.size,(30,40,110)); b=Image.blend(b,_IC.multiply(b,navy),0.45)
        edges=b.convert('L').filter(_IF.FIND_EDGES).filter(_IF.GaussianBlur(2))
        ea=_np.array(edges).astype(_np.float32)/255.0; arr=_np.array(b).astype(_np.float32)
        for i,c in enumerate(rim): arr[...,i]=_np.clip(arr[...,i]+ea*c*0.9,0,255)
        return Image.fromarray(arr.astype(_np.uint8),'RGB')
except Exception:
    pass

# --- Fitted wardrobe (2026-12-26 fix): clothes ON the character, not a picture in front ---
# Garment layers are built from the model's own body-part alpha masks + model.json
# pivots/bboxes, and composited in the model's z-order:
#   torso garment (torso+hips row-extents, smoothed) right after the torso part,
#   each sleeve (dilated upper_arm/forearm mask) right after its arm part,
#   hood behind the head, hands/weapon/head stay above the clothes.
# Sleeves take the same pivot rotations as their arm segments, so they follow movement.
# Base is black/grayscale; tint_outfit() recolors it. Details use secondary/accent.
import numpy as _np2
from PIL import ImageFilter as _IF2

FITTED={
 # hem: fraction of canvas height; sleeve: 'full'|'upper'|'wide'; pad: dilation px @1020h
 'hoodie': dict(hem=.565,sleeve='full', pad=8,hood=True,pocket=True),
 'jacket': dict(hem=.585,sleeve='full', pad=8, collar=True,zipper=True),
 'dress':  dict(hem=.78, sleeve='upper',pad=8, belt=True,flare=.16),
 'robe':   dict(hem=.82, sleeve='wide', pad=12,collar=True,belt=True,flare=.13),
 'armor':  dict(hem=.55, sleeve='upper',pad=13,plates=True),
 'suit':   dict(hem=.60, sleeve='full', pad=8, collar=True,buttons=True),
}

def _parts(engine,model):
    base=os.path.join(engine,'assets2d/models',model)
    meta=json.load(open(os.path.join(base,'model.json')))
    canvas=(meta['canvas']['width'],meta['canvas']['height'])
    imgs={}
    for p in meta['parts']:
        if p.get('empty'): continue
        f=os.path.join(base,p['file'])
        if os.path.exists(f): imgs[p['name']]=Image.open(f).convert('RGBA').resize(canvas)
    return meta,canvas,imgs

def _alpha(img): return _np2.array(img)[...,3]>40

def _dilate(mask,px):
    if px<=0: return mask
    im=Image.fromarray((mask*255).astype('uint8')).filter(_IF2.MaxFilter(2*int(px)+1))
    return _np2.array(im)>40

def _erode(mask,px):
    im=Image.fromarray(((~mask)*255).astype('uint8'))
    small=im.resize((max(1,im.width//2),max(1,im.height//2)))
    small=small.filter(_IF2.MaxFilter(max(3,int(px)|1)))
    return _np2.array(small.resize(im.size))<40
def _smooth(v,win):
    if win<3: return v
    k=_np2.ones(win)/win
    return _np2.convolve(_np2.pad(v,win//2,mode='edge'),k,mode='valid')[:len(v)]

def _body_mask(imgs,canvas,hem_y,flare=0.0,width=1.0):
    """Fitted torso/skirt silhouette: per-row extents of torso+hips (+thighs below
    hips for long garments), smoothed so band-cut artifacts/wedges don't spike."""
    W,H=canvas
    src=_np2.zeros((H,W),bool)
    for n in ('torso','hips'):
        if n in imgs: src|=_alpha(imgs[n])
    hip_bottom=0
    # neck = top of torso rows that have real width
    rows=_np2.where(src.any(axis=1))[0]
    neck=int(rows[0])+int(H*.012) if len(rows) else int(H*.15)
    if hem_y>int(H*.62):  # long garment: follow thighs too
        for n in ('thigh_left','thigh_right'):
            if n in imgs: src|=_alpha(imgs[n])
    anyrow=src.any(axis=1); left=_np2.argmax(src,axis=1); right=W-1-_np2.argmax(src[:,::-1],axis=1)
    cx=_np2.where(anyrow,(left+right)/2,W/2.0); hw=_np2.where(anyrow,(right-left)/2,0.0)
    good=hw>4
    if not good.any(): return _np2.zeros((H,W),bool),neck
    idx=_np2.arange(H)
    cx=_np2.interp(idx,idx[good],cx[good]); hw=_np2.interp(idx,idx[good],hw[good])
    # cap spikes (top-bar/wedge artifacts) against local median width
    med=_np2.median(hw[neck:hem_y]) if hem_y>neck else _np2.median(hw[good])
    hw=_np2.minimum(hw,med*1.35)
    win=max(9,int(H*.045))|1
    cx=_smooth(cx,win); hw=_smooth(hw,win)*width
    # flare below hips for robe/dress
    hip_y=int(H*.52)
    if flare and hem_y>hip_y:
        t=_np2.clip((idx-hip_y)/max(1,hem_y-hip_y),0,1)
        hw=hw*(1+flare*2.2*t)
    waist=_np2.exp(-((idx-int(H*.46))/(H*.075))**2); hw=hw*(1-.11*waist)
    xs=_np2.arange(W)[None,:]
    mask=(_np2.abs(xs-cx[:,None])<=hw[:,None])
    mask[:neck]=False; mask[hem_y:]=False
    # rounded hem + shoulders: shrink half-width near both ends
    for y in range(neck,hem_y):
        edge=min(y-neck,hem_y-y)
        if edge<14:
            f=.82+.18*edge/14
            mask[y]=_np2.abs(xs[0]-cx[y])<=hw[y]*f
    return mask,neck

def _shade_base(mask,canvas):
    """Black/grayscale garment base with soft cross-body shading (recolorable)."""
    H,W=mask.shape
    er=_erode(mask,7); core=_erode(mask,21)
    lum=_np2.full((H,W),20.0); lum[er]=52.0; lum[core]=86.0
    lum=_np2.array(Image.fromarray(lum.astype('uint8')).filter(_IF2.GaussianBlur(10))).astype(float)
    grad=_np2.linspace(1.15,.78,W)[None,:]*_np2.linspace(1.06,.9,H)[:,None]
    lum=_np2.clip(lum*grad,0,115)
    out=_np2.zeros((H,W,4),'uint8')
    for i in range(3): out[...,i]=lum
    out[...,3]=_np2.array(Image.fromarray((mask*255).astype('uint8')).filter(_IF2.GaussianBlur(1.2)))
    return Image.fromarray(out,'RGBA')

def _rim(img,mask,accent,width=3):
    er=_erode(mask,width)
    edge=mask&~er
    a=_np2.array(img); a[edge]=accent+(255,)
    glow=Image.fromarray(((edge)*160).astype('uint8')).filter(_IF2.GaussianBlur(4))
    g=Image.new('RGBA',img.size,accent+(0,)); g.putalpha(glow)
    base=Image.new('RGBA',img.size,(0,0,0,0)); base.alpha_composite(g); base.alpha_composite(Image.fromarray(a,'RGBA'))
    return base

def _details(img,mask,name,meta,canvas,secondary,accent,neck,hem_y):
    W,H=canvas; d=ImageDraw.Draw(img,'RGBA')
    rows=_np2.where(mask.any(axis=1))[0]
    if not len(rows): return img
    def row_cx(y):
        xs=_np2.where(mask[y])[0]; return (xs[0]+xs[-1])/2,(xs[-1]-xs[0])/2
    cx,hw=row_cx(min(neck+int(H*.06),hem_y-2))
    lw=max(3,int(W*.008))
    if FITTED[name].get('zipper'):
        pts=[(row_cx(y)[0],y) for y in range(neck+6,hem_y-4,12)]
        d.line(pts,fill=accent+(255,),width=lw)
    if FITTED[name].get('collar'):
        d.polygon([(cx-hw*.42,neck),(cx+hw*.42,neck),(cx,neck+H*.085)],fill=secondary+(255,))
        d.line([(cx-hw*.42,neck),(cx,neck+H*.085),(cx+hw*.42,neck)],fill=accent+(255,),width=lw)
    if FITTED[name].get('pocket'):
        y0=hem_y-int(H*.085); pcx,phw=row_cx(y0)
        d.rounded_rectangle([pcx-phw*.52,y0,pcx+phw*.52,hem_y-int(H*.018)],
                            radius=int(H*.02),fill=secondary+(255,),outline=accent+(255,),width=lw)
    if FITTED[name].get('belt'):
        y0=int(H*.475); bcx,bhw=row_cx(y0)
        d.rectangle([bcx-bhw,y0,bcx+bhw,y0+int(H*.032)],fill=secondary+(255,))
        d.rectangle([bcx-int(W*.03),y0,bcx+int(W*.03),y0+int(H*.032)],fill=accent+(255,))
    if FITTED[name].get('plates'):
        for i in range(3):
            y0=neck+int(H*(.035+i*.085)); pcx,phw=row_cx(y0)
            d.line([(pcx-phw*.92,y0),(pcx+phw*.92,y0)],fill=accent+(255,),width=lw+1)
    if FITTED[name].get('buttons'):
        for i in range(3):
            y=neck+int(H*(.10+i*.07)); bcx,_=row_cx(y); r=max(4,int(W*.012))
            d.ellipse([bcx-r,y-r,bcx+r,y+r],fill=accent+(255,))
    # clip details to garment
    a=_np2.array(img); m=_np2.array(Image.fromarray((mask*255).astype('uint8')).filter(_IF2.GaussianBlur(1)))
    a[...,3]=_np2.minimum(a[...,3],m)
    return Image.fromarray(a,'RGBA')

def garment_layers(engine,model,outfit,primary,secondary,accent,width=1.0,length=None,flare=None):
    """Returns {layer_name: RGBA black-base-tinted garment layer} in model canvas.
    Layer names: 'garment_torso','sleeve_upper_left/right','sleeve_forearm_left/right','hood'."""
    meta,canvas,imgs=_parts(engine,model); W,H=canvas
    spec=FITTED[outfit]; scale=H/1020.0
    hem_y=int(H*(length if length else spec['hem']))
    mask,neck=_body_mask(imgs,canvas,hem_y,flare=spec.get('flare',0) if flare is None else flare,width=width)
    mask=_dilate(mask,int(spec['pad']*scale*.55))
    _rows=_np2.where(mask.any(axis=1))[0]
    if len(_rows):
        _xs=_np2.where(mask[neck+4])[0]; _cx=(_xs[0]+_xs[-1])/2; _hw=(_xs[-1]-_xs[0])/2
        _y1=min(H,neck+int(H*.05)); _yy,_xx=_np2.mgrid[neck:_y1,0:W]
        mask[neck:_y1]&=~(((_xx-_cx)/max(8,_hw*.30))**2+((_yy-neck)/max(6,H*.022))**2<1)  # neckline
    torso=_details(tint_outfit(_shade_base(mask,canvas),primary),mask,outfit,meta,canvas,secondary,accent,neck,hem_y)
    layers={'garment_torso':_rim(torso,mask,accent,width=2)}
    # sleeves from the arm parts themselves
    for side in ('left','right'):
        for seg in ('upper_arm','forearm'):
            n=f'{seg}_{side}'
            if n not in imgs: continue
            if spec['sleeve']=='upper' and seg=='forearm': continue
            pad=spec['pad']*(1.5 if spec['sleeve']=='wide' and seg=='forearm' else 1.0)
            sm=_dilate(_alpha(imgs[n]),int(pad*scale))
            if seg=='forearm' and spec['sleeve']=='full':
                # cuff: stop before the hand
                hand=imgs.get(f'hand_{side}')
                if hand is not None: sm&=~_dilate(_alpha(hand),int(4*scale))
            _bb=[q for q in meta['parts'] if q['name']==n][0]['bbox']
            if _bb and (_bb[3]-_bb[1])*H>(_bb[2]-_bb[0])*W*1.4:
                _y0,_y1=int(_bb[1]*H),int(_bb[3]*H)
                for _y in range(_y0,_y1):
                    _xs=_np2.where(sm[_y])[0]
                    if len(_xs)>6:
                        _c=(_xs[0]+_xs[-1])/2; _f=1-.30*(_y-_y0)/max(1,_y1-_y0)
                        sm[_y]=_np2.abs(_np2.arange(W)-_c)<=(_xs[-1]-_xs[0])/2*_f
            sl=tint_outfit(_shade_base(sm,canvas),primary)
            layers[f'sleeve_{seg}_{side}']=_rim(sl,sm,accent,width=2)
    if spec.get('hood') and 'head' in imgs:
        hb=[p for p in meta['parts'] if p['name']=='head'][0]['bbox']
        hcx=(hb[0]+hb[2])/2*W; hy=hb[3]*H
        hm=_np2.zeros((H,W),bool); _y0=max(0,int(hy-H*.08)); _y1=min(H,int(hy+H*.06))
        yy,xx=_np2.mgrid[_y0:_y1,0:W]
        hm[_y0:_y1]=(((xx-hcx)/(W*.17))**2+((yy-(hy-H*.01))/(H*.06))**2<1)&(yy>hy-H*.045)
        hood=tint_outfit(_shade_base(hm,canvas),secondary)
        layers['hood']=_rim(hood,hm,accent,width=2)
    return layers,meta,canvas,imgs

def _rot(img,angle,pivot_px):
    if not angle: return img
    return img.rotate(angle,center=pivot_px,resample=Image.BICUBIC)

def render_fitted(engine,bg,outfit,model='blue-duelist',primary=(34,68,170),
                  secondary=(22,34,77),accent=(56,182,255),bg_tint=None,
                  model_scale=1.0,pose=None,keep_cloth=False,**shape):
    """Character wearing a fitted outfit on a neon background.
    pose: {'upper_arm_right':deg,'forearm_right':deg,...} rotations about model.json
    pivots; sleeves/hands/weapon follow their arm chain."""
    pose=pose or {}
    layers,meta,canvas,imgs=garment_layers(engine,model,outfit,primary,secondary,accent,
        width=shape.get('width') or 1.0,length=shape.get('length'),flare=shape.get('flare'))
    W,H=canvas
    piv={p['name']:(p['pivot'][0]*W,p['pivot'][1]*H) for p in meta['parts']}
    def transforms(name):
        # FK: forearm bend about elbow first, then whole arm about shoulder
        t=[]
        for side in ('left','right'):
            if name in (f'forearm_{side}',f'hand_{side}',f'sleeve_forearm_{side}') or (name=='weapon' and side=='right'):
                if pose.get(f'forearm_{side}'): t.append((pose[f'forearm_{side}'],piv[f'forearm_{side}']))
            if name in (f'upper_arm_{side}',f'forearm_{side}',f'hand_{side}',
                        f'sleeve_upper_arm_{side}',f'sleeve_forearm_{side}') or (name=='weapon' and side=='right'):
                if pose.get(f'upper_arm_{side}'): t.append((pose[f'upper_arm_{side}'],piv[f'upper_arm_{side}']))
        return t
    def place(canvas_img,img,name):
        for ang,pv in transforms(name): img=_rot(img,ang,pv)
        canvas_img.alpha_composite(img)
    char=Image.new('RGBA',canvas,(0,0,0,0))
    for p in sorted(meta['parts'],key=lambda x:x.get('z',0)):
        n=p['name']
        if n=='cloth' and not keep_cloth: continue
        if n in imgs: place(char,imgs[n],n)
        if n=='torso':
            if 'hood' in layers: place(char,layers['hood'],'hood')  # behind garment+head
            place(char,layers['garment_torso'],'garment_torso')
        for seg in ('upper_arm','forearm'):
            ln=f'sleeve_{seg}_{n.rsplit("_",1)[-1]}' if n.startswith(seg) else None
            if ln and ln in layers: place(char,layers[ln],ln)
    FW,FH=1080,1920
    b=ImageOps.fit(Image.open(os.path.join(engine,'assets2d/backgrounds',bg+'.png')).convert('RGB'),(FW,FH))
    if bg_tint: b=Image.blend(b,Image.new('RGB',(FW,FH),bg_tint),.35)
    out=b.convert('RGBA')
    mh=int(FH*.86*model_scale); mw=int(char.width*mh/char.height)
    out.alpha_composite(char.resize((mw,mh),Image.LANCZOS),((FW-mw)//2,FH-mh-50))
    return out.convert('RGB')

if __name__=='__main__':
    eng=ENGINES[0]
    tiles=[
      render(eng,'moonlit-keep','hoodie',model='blue-duelist',primary=(170,30,45),secondary=(90,15,35),accent=(255,210,80),pose={'upper_arm_right':-38,'forearm_right':-18}),
      render(eng,'blue-hour','jacket',model='red-duelist',primary=(15,130,145),secondary=(10,60,80),accent=(180,255,255),pose={'upper_arm_right':34,'forearm_right':22}),
      render(eng,'forest-sanctuary','robe',model='sheet05-06-average-man',primary=(105,50,175),secondary=(55,25,95),accent=(255,170,255),pose={'upper_arm_right':-42,'forearm_right':-25,'upper_arm_left':18}),
      render(eng,'harvest-moon','hoodie',model='sheet04-06-curvy-woman',primary=(20,145,80),secondary=(12,75,45),accent=(220,255,190),pose={'upper_arm_left':40,'forearm_left':20,'upper_arm_right':-20}),
    ]
    sheet=Image.new('RGB',(1080,1920),(10,10,30))
    for i,t in enumerate(tiles):
        sheet.paste(t.resize((540,960)),((i%2)*540,(i//2)*960))
    out='/home/hatch/workspace/your_files/wardrobe-fitted-proof.jpg'
    sheet.save(out,quality=90); print(out,sheet.size)
