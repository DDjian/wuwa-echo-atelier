"""Compile the local, read-only 151 resource map. No network or image assets."""
from decimal import Decimal
from pathlib import Path
import json
import argparse, hashlib, os, tempfile

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('map', nargs='?', type=Path, default=os.getenv('WUWA_MAP'))
parser.add_argument('--output', type=Path, default=Path(__file__).with_name('baseline.json'))
parser.add_argument('--previous', type=Path)
args = parser.parse_args()
if not args.map or not args.map.is_dir():
    parser.error('supply a resource/map directory or WUWA_MAP')
root = args.map.resolve()
if args.output.resolve().is_relative_to(root):
    parser.error('output must be outside resource/map')
out = Path(__file__).parent
roles, sets, echoes, profiles, builds = {}, {}, {}, [], []
elements = '冷凝 热熔 导电 气动 衍射 湮灭'.split()
# First appearance, oldest first. Keep aliases keyed by ID, independent of file order.
search = {
    1102: 'SH',  # 散华
    1103: 'BZ',  # 白芷
    1104: 'LY',  # 凌阳
    1202: 'CX',  # 炽霞
    1203: 'AK',  # 安可
    1204: 'MTF',  # 莫特斐
    1301: 'KKL',  # 卡卡罗
    1303: 'YW',  # 渊武
    1402: 'YY',  # 秧秧
    1403: 'QS',  # 秋水
    1405: 'JX',  # 鉴心
    1501: 'PBZYS',  # 漂泊者·衍射
    1502: 'PBZYS',  # 漂泊者·衍射
    1503: 'WLN',  # 维里奈
    1601: 'TQ',  # 桃祈
    1602: 'DJ',  # 丹瑾
    1604: 'PBZYM',  # 漂泊者·湮灭
    1605: 'PBZYM',  # 漂泊者·湮灭
    1404: 'JY',  # 忌炎
    1302: 'YL',  # 吟霖
    1304: 'JX',  # 今汐
    1205: 'CL',  # 长离
    1105: 'ZZ',  # 折枝
    1305: 'XLY',  # 相里要
    1505: 'SAR 岸宝',  # 守岸人
    1106: 'YH',  # 釉瑚
    1603: 'C',  # 椿
    1504: 'DD',  # 灯灯
    1107: 'KLT',  # 珂莱塔
    1606: 'LKK',  # 洛可可
    1506: 'FB',  # 菲比
    1206: 'BLT',  # 布兰特
    1607: 'KTLL',  # 坎特蕾拉
    1406: 'PBZQD',  # 漂泊者·气动
    1408: 'PBZQD',  # 漂泊者·气动
    1507: 'ZN',  # 赞妮
    1407: 'XK',  # 夏空
    1409: 'KTX 小卡 卡提',  # 卡提希娅
    1207: 'LP',  # 露帕
    1608: 'FLL',  # 弗洛洛
    1306: 'AGST',  # 奥古斯塔
    1410: 'YN',  # 尤诺
    1208: 'JBLL',  # 嘉贝莉娜
    1411: 'CY',  # 仇远
    1508: 'QX',  # 千咲
    1307: 'BL',  # 卜灵
    1509: 'LN',  # 琳奈
    1209: 'MN',  # 莫宁
    1210: 'AMS 小爱',  # 爱弥斯
    1510: 'LHS',  # 陆·赫斯
    1412: 'XGLK',  # 西格莉卡
    1108: 'FX',  # 绯雪
    1211: 'DNY',  # 达妮娅
    1308: 'LBK',  # 丽贝卡
    1511: 'LX',  # 露西
    1109: 'LSL 洛瑟拉',  # 洛瑟菈
    1610: 'YYXL',  # 秧秧·玄翎
    1110: 'SS',  # 穗穗
    1309: 'PBZDD',  # 漂泊者·导电
    1310: 'PBZDD',  # 漂泊者·导电
    1413: 'QX',  # 清宵
    1212: 'JR',  # 景燃
    1311: 'X',  # 心
    1312: 'SM',  # 锁暝
    1512: 'LL',  # 莉莉
    1213: 'AN',  # 安娜
    1513: 'LXE',  # 露希尔
}
release = {rid: n for n, rid in enumerate(search, 1)}

def read(path):
    return json.loads((root/path).read_text(), parse_float=Decimal)

def fixed(x, unit=5000000):
    assert int(x*unit)==x*unit, x
    return int(x*unit)

def label(k):
    return k.replace('共鸣解放','解放').replace('共鸣技能','技能').removesuffix('加成')

def prop(k):
    return '小'+k if k in ('攻击','生命','防御') else label(k.rstrip('%'))

for entry in read('limit.json')['charList']:
    release.setdefault(int(entry['charId']), len(release) + 1)

roster=json.loads((out/'roster.json').read_text())
guides=json.loads((out/'energy_guides.json').read_text())
for f in sorted(root.glob('character/*/calc*.json')):
    d=read(f)
    rid=0 if f.parent.name=='default' else int(f.parent.name)
    if rid and rid not in roles:
        c=read(f'detail_json/char/{rid}.json')
        roles[rid] = dict(name=c['name'], element=elements[c['attributeId']-1],
                          search=search.get(rid, ''), releaseOrder=release[rid],starLevel=c['starLevel'],**roster.get(str(rid),dict(group="",major=0,releasedOn=None,energyRecommendedBp=None,energyRules=[])))
        role = roles[rid]
        if role['energyRecommendedBp'] is not None:
            role['energySource'] = '小维推荐'
        elif guide := guides.get(str(rid)):
            role.update(energyRecommendedBp=guide['percent'] * 100,
                        energyRules=guide.get('rules', []), energySource='攻略推荐')
        branches=[]
        for b in c.get('skillBranches') or []:
            name=b['name'].split('·')[-1]
            branches.append(dict(id=f'{rid}:{name}',name=name,echoModal={'霜渐':'frost','声骸':'phantom'}[name] if rid==1109 else ''))
        if branches:
            assert len({b['id'] for b in branches})==len(branches) and c['skillBranches'][0]['isDefault']
            roles[rid].update(branches=branches,wikiDefault=branches[0]['id'],panelFallback=branches[int(rid==1109)]['id'])
    sub={prop(k):fixed(v) for k,v in d['sub_props'].items() if not k.endswith('加成')}
    for k,w in zip(['普攻伤害','重击伤害','技能伤害','解放伤害'], d['skill_weight'],strict=True):
        sub[k]=fixed(w*d['sub_props']['技能伤害加成'])
    main={}
    for cost,weights in d['main_props'].items():
        main[cost]={prop(k):fixed(v) for k,v in weights.items() if k!='属性伤害加成'}
        if cost=='3':
            for el in elements:
                main[cost][el+'伤害']=fixed(weights['属性伤害加成']) if rid and roles[rid]['element']==el else 0
    profiles.append(dict(role=rid,variant=f.stem,name=d['name'],main=main,sub=sub,
        base=[fixed(x,1000000) for x in d['score_max']],grades=[[fixed(x,5000) for x in row] for row in d['props_grade']],
        **{k[-1]:[label(v) for v in vs] for k,vs in d['grade'].items()}))
for k,name in read('sonata_id.json').items():
    effects=read(f'detail_json/sonata/{k}.json')['set']
    sets[int(k)]=dict(name=name,effects={n:x['desc'] for n,x in effects.items()},boundOnly=int(k)>=19)
for f in root.glob('character/*/condition.json'):
    rid=int(f.parent.name)
    conditions=[]
    for rule in read(f):
        variant=rule['choose'].removesuffix('.json')
        assert any(p['role']==rid and p['variant']==variant for p in profiles)
        clause=dict(variant=variant)
        for part in rule['sub'] if rule['op']=='&&' else [rule]:
            if (part['key'],part['op'])==('modal','='):
                assert part['value'] in {b['echoModal'] for b in roles[rid]['branches']}
                clause['modal']=part['value']
            elif (part['key'],part['op'])==('sonata_5','in'):
                name,=part['value']
                clause['set5'],=[i for i,v in sets.items() if v['name']==name]
            else: raise ValueError(part)
        conditions.append(clause)
    roles[rid]['conditions']=conditions
for f in sorted(root.glob('detail_json/echo/*.json')):
    d=read(f)
    echoes[f.stem]=dict(name=d['name'],cost=[1,3,4,4][d['intensityCode']],groups=list(map(int,d['group'])))
for r,c,*partners in json.loads((out/'curated.json').read_text()):
    parts=[c] + [s for s in partners if s]
    bid='b'+'-'.join(map(str,[r,c,*partners]))
    assert r in roles and all(str(n) in sets[s]['effects'] for s,n in zip(parts,{1:[5],2:[3,2],3:[1,2,2]}[len(parts)],strict=True))
    builds.append(dict(id=bid,roleId=r,parts=parts,alternative=(r,c) in [(1209,7),(1410,8),(1411,8),(1105,8),(1204,13),(1302,3)],scenario={(1211,28):'聚爆',(1211,31):'集谐',(1213,39):'恒谐',(1213,24):'震谐',(1311,38):'同奏'}.get((r,c),'通用')))
# Newly released roles can be selected before a curated build is available.
assert set(search) <= {b['roleId'] for b in builds}
assert set(roles) == {p['role'] for p in profiles if p['role'] and p['variant'] == 'calc'}
assert len(sets) >= 39 and len(profiles) >= 71
# Fixed 1/10000 units, keyed by ascension * 100 + level (boundary levels repeat).
def growth(stats, extract):
    return {int(stage)*100 + int(level): extract(values)
            for stage, levels in stats.items() for level, values in levels.items()}

role_base = {rid: growth(read(f'detail_json/char/{rid}.json')['stats'],
             lambda v: [round(v[k]*10000) for k in ('life','atk','def')]) for rid in roles}
weapon_base = {int(f.stem): growth(read(f)['stats'],
               lambda v: round(next(row['value'] for row in v if row['name']=='攻击' and not row['isPercent'])*10000))
               for f in sorted(root.glob('detail_json/weapon/*.json')) if f.stem.isdecimal()}
assert weapon_base
baseline=dict(roleBase=role_base,weaponBase=weapon_base,aliases={15:16},roles=roles,sets=sets,echoes=echoes,profiles=profiles,builds=builds)

def digest(obj):
    content = {str(k):v for k,v in obj.items() if k != 'revision'}
    # Convert integer map keys before sorting so JSON readback is identical.
    encoded = json.dumps(json.loads(json.dumps(content)), sort_keys=True, separators=(',', ':'))
    return hashlib.sha256(encoded.encode()).hexdigest()

previous = args.previous or (args.output if args.output.exists() else out/'baseline.json')
old = json.loads(previous.read_bytes()) if previous.exists() else {'revision':0}
revision = old['revision']
if type(revision) is not int or not 0 <= revision < 2**64-1:
    raise ValueError('invalid previous revision')
checksum = digest(baseline)
changed = checksum != digest(old)
baseline['revision'] = revision + int(changed)
print('changed' if changed else 'unchanged', baseline['revision'], checksum)
with tempfile.NamedTemporaryFile(dir=args.output.parent, delete=False) as f:
    # Keep the large level tables compact, one line per character or weapon.
    tables = {key: baseline.pop(key) for key in ('roleBase', 'weaponBase')}
    text = json.dumps(baseline,ensure_ascii=False,sort_keys=True,indent=1)[:-2]
    for key, table in tables.items():
        rows = [f'  "{i}": ' + json.dumps(row,sort_keys=True,separators=(',', ':'))
                for i, row in sorted(table.items())]
        text += ',\n "' + key + '": {\n' + ',\n'.join(rows) + '\n }'
    f.write((text+'\n}\n').encode())
os.replace(f.name,args.output)
