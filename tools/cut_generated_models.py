from PIL import Image, ImageFilter
import numpy as np, os, json, shutil
from scipy import ndimage
root=os.path.expanduser('~/workspace/engine-new28dec-original')
models=os.path.join(root,'assets2d/models')
names=sorted(os.listdir(models))
# order must match generation lists, not sorted: define
order="""blue-duelist red-duelist sheet04-01-thin-tall sheet04-02-fat sheet04-03-muscular-tall sheet04-04-child sheet04-05-slim-woman sheet04-06-curvy-woman sheet04-07-elder-hunched sheet04-08-stocky-muscular sheet05-01-pregnant sheet05-02-wheelchair sheet05-03-tall-dress sheet05-04-short-fat sheet05-05-runner
sheet05-06-average-man sheet05-07-backpack-girl sheet05-08-muscular sheet05-09-hunched-belly sheet05-10-toddler sheet06-01-sumo sheet06-02-ballerina sheet06-03-basketball-tall sheet06-04-grandmother sheet06-05-bodybuilder-woman sheet06-06-slouch-teen sheet06-07-crutches sheet06-08-robe-woman sheet06-09-dwarf sheet06-10-big-round-head
sheet07-01-boxer sheet07-02-thin-old-cane sheet07-03-fat-tall sheet07-04-small-girl sheet07-05-swimmer-woman sheet07-06-prosthetic-man sheet07-07-short-fat-round sheet07-08-broad-hips-woman sheet07-09-lanky-man sheet07-10-baby-crawling sheet08-01-chef sheet08-02-doctor sheet08-03-farmer sheet08-04-bride sheet08-05-soldier
sheet08-06-monk sheet08-07-clown sheet08-08-astronaut sheet08-09-witch sheet08-10-king sheet09-01-pirate sheet09-02-dancer sheet09-03-ball-man sheet09-04-twins sheet09-05-giant sheet09-06-tiny-woman sheet09-07-suit-man sheet09-08-suit-woman sheet09-09-walker-elder sheet09-10-skateboard-youth""".split()
assert len(order)==60 and set(order)==set(names), (len(order), set(order)^set(names))
sheets=['5bcf87af-80a9-446d-b0bd-3af1c3993793','ac43c005-c4d3-4c8f-b318-864c5e00a0e8','118afdc0-c14e-44e2-acda-6c4dbdae7937','28abd596-119b-4bc8-b86f-efe306bdcabf']
base=os.path.expanduser('~/workspace/neon-gen-models/sheets/media-generation-character-model-sheet-exactly-0-%s.webp')
# save geometry templates
templates={n:json.load(open(os.path.join(models,n,'model.json'))) for n in order}
# delete old code-drawn completely
shutil.rmtree(models); os.makedirs(models)
W,H=700,1020
for si,s in enumerate(sheets):
    im=Image.open(base%s).convert('RGB'); iw,ih=im.size
    for idx in range(15):
        name=order[si*15+idx]; col,row=idx%5,idx//5
        x0,x1=int(col*iw/5),int((col+1)*iw/5); y0,y1=int(row*ih/3),int((row+1)*ih/3)
        cell=im.crop((x0,y0,x1,y1))
        a=np.asarray(cell).astype(np.int16); bright=a.max(axis=2)
        mask=bright>22
        mask=ndimage.binary_closing(mask,structure=np.ones((5,5)))
        filled=ndimage.binary_fill_holes(mask)
        # remove tiny specks outside filled main: label filled, keep comps >200px or >2% largest
        lab,n=ndimage.label(filled)
        if n:
            sizes=ndimage.sum(np.ones_like(lab),lab,range(1,n+1))
            keep=np.zeros_like(filled)
            for i,sz in enumerate(sizes,1):
                sl=ndimage.find_objects(lab)[i-1]
                if sz>250 and not (sl[0].start==0 or sl[0].stop>=filled.shape[0]) or sz==sizes.max(): keep[lab==i]=True
            filled=keep
        alpha=np.where(filled,255,0).astype(np.uint8)
        # soften: alpha from brightness at rim + filled interior
        rgba=np.dstack([np.asarray(cell),alpha])
        # lift interior slightly so silhouette reads on dark bg: add rim color tint inside where near-black
        img=Image.fromarray(rgba,'RGBA')
        # scale cell uniformly to fit canvas height 950
        scale=min(920/cell.height,650/cell.width)
        nw,nh=int(cell.width*scale),int(cell.height*scale)
        img=img.resize((nw,nh),Image.LANCZOS)
        canvas=Image.new('RGBA',(W,H),(0,0,0,0))
        canvas.alpha_composite(img,((W-nw)//2,1020-nh-30))
        arr=np.asarray(canvas).copy()
        # arm regions from template pivots approx: left x<0.37W, right x>0.63W, y 0.16H-0.64H
        yy,xx=np.mgrid[0:H,0:W]
        left=(xx<0.375*W)&(yy>0.15*H)&(yy<0.65*H)
        right=(xx>0.625*W)&(yy>0.15*H)&(yy<0.65*H)
        # only arm pixels that are separated-ish: keep all in region (dresses/wheelchair will include side bits; acceptable, trunk keeps overlap inset)
        def layer(region=None,exclude=None):
            out=arr.copy()
            m=np.ones((H,W),bool)
            if region is not None: m&=region
            if exclude is not None: m&=~exclude
            out[~m,3]=0
            return Image.fromarray(out,'RGBA')
        d=os.path.join(models,name); os.makedirs(os.path.join(d,'parts'))
        canvas.save(os.path.join(d,'body.png'))
        # trunk excludes outer arm zones but keeps shoulder overlap strip
        trunk_excl=((xx<0.335*W)|(xx>0.665*W))&(yy>0.17*H)&(yy<0.63*H)
        layer(exclude=trunk_excl).save(os.path.join(d,'trunk.png'))
        layer(region=left).save(os.path.join(d,'arm_left.png'))
        layer(region=right).save(os.path.join(d,'arm_right.png'))
        tpl=templates[name]
        for p in tpl['parts']:
            bx=p['bbox']; reg=(xx>=bx[0]*W)&(xx<=bx[2]*W)&(yy>=bx[1]*H)&(yy<=bx[3]*H)
            layer(region=reg).save(os.path.join(d,p['file']))
            p['empty']=bool((arr[:,:,3][reg]>10).sum()<20)
        tpl['notes']='Generated 2026-12-28 with image generation model (neon sheet, faceless), cut into layered trunk + free arms; old code-drawn models deleted.'
        tpl['faceless']=True; tpl['layered']=True; tpl['arms']='free'
        json.dump(tpl,open(os.path.join(d,'model.json'),'w'),indent=1)
        print(name, int((arr[:,:,3]>10).sum()))
print('done',len(os.listdir(models)))
