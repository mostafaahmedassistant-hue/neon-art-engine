import sys; sys.path.insert(0,'tools')
from PIL import Image
from anime_helpers import consistency, interpolate, colorize
Image.new('RGB',(20,20),(255,0,0)).save('/tmp/red.png')
Image.new('RGB',(20,20),(0,0,255)).save('/tmp/blue.png')
assert consistency('/tmp/red.png',['#ff0000'])['#ff0000']==1.0
assert interpolate('/tmp/red.png','/tmp/blue.png','/tmp/mid',3)==3
Image.open('/tmp/mid_002.png')
colorize('/tmp/red.png',[[0,0,'#00ff00']],'/tmp/col.png')
assert Image.open('/tmp/col.png').getpixel((5,5))==(0,255,0)
print('anime_helpers PASS')
