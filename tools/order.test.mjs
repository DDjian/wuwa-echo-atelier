// node --test tools/order.test.mjs; WUWA_MAP enables the generator fixture.
import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, readFileSync, rmSync, symlinkSync, writeFileSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { tmpdir } from 'node:os';
import { catalogOrder, rolePool } from '../ui/order.ts';

const read = path => JSON.parse(readFileSync(path, 'utf8'));
test('newest first within each favorite group and across sets', () => {
  const { roles, sets } = read('data/baseline.json');
  const { ids, setIds } = catalogOrder(roles, sets, {});
  assert.deepEqual(setIds, Object.keys(sets).map(Number).sort((a,b) => b-a));
  assert.ok(ids.indexOf(1513) < ids.indexOf(1213));
  assert.ok(ids.indexOf(1213) < ids.indexOf(1210));
  assert.ok(ids.indexOf(1210) < ids.indexOf(1102));
  assert.deepEqual(catalogOrder(roles, sets, {1102: true, 1210: true}).ids.slice(0, 2), [1210, 1102]);
});

test('future roles follow limit insertion order, not numeric ID', {skip: !process.env.WUWA_MAP}, t => {
  const root = resolve(process.env.WUWA_MAP);
  const tmp = mkdtempSync(join(tmpdir(), 'order-'));
  t.after(() => rmSync(tmp, {recursive:true, force:true}));
  const map = join(tmp, 'map');
  for (const folder of ['character', 'detail_json/char']) {
    mkdirSync(join(map, folder), {recursive:true});
    for (const name of readdirSync(join(root, folder))) {
      symlinkSync(join(root, folder, name), join(map, folder, name));
    }
  }
  for (const file of ['sonata_id.json', 'detail_json/weapon', 'detail_json/sonata', 'detail_json/echo'])
    symlinkSync(join(root, file), join(map, file));
  const limit = read(join(root, 'limit.json'));
  for (const id of [1901, 1001]) {
    limit.charList.push({charId:id});
    mkdirSync(join(map, 'character', String(id)));
    symlinkSync(join(root, 'character/1102/calc.json'), join(map, `character/${id}/calc.json`));
    symlinkSync(join(root, 'detail_json/char/1102.json'), join(map, `detail_json/char/${id}.json`));
  }
  writeFileSync(join(map, 'limit.json'), JSON.stringify(limit));
  const output = join(tmp, 'rules.json');
  execFileSync('python3', ['data/build.py', map, '--output', output]);
  const { roles, sets } = read(output);
  assert.deepEqual(catalogOrder(roles, sets, {}).ids.slice(0,2), [1001,1901]);
  assert.equal(roles[1210].search, read('data/baseline.json').roles[1210].search);
});

test('pin before favorites, synced union favorites, full and disconnected views', () => {
  const { roles, sets } = read('data/baseline.json');
  const star = {1213:true,1210:false};
  const {ids} = catalogOrder(roles, sets, star, {1102:true});
  assert.deepEqual(ids.slice(0,2),[1102,1213]);
  assert.deepEqual(rolePool(ids,[1102,1513,1513],star,false),[1102,1213,1513]);
  assert.deepEqual(rolePool(ids,[],star,false),ids);
  assert.deepEqual(rolePool(ids,[1102],star,true),ids);
});
import {rosterOrder,gridMove,groups} from '../ui/order.ts';
test('reviewed release groups, defaults and two dimensional cursor',()=>{
 const {roles}=read('data/baseline.json'), ids=Object.keys(roles).map(Number);
 assert.deepEqual(groups.map(g=>rosterOrder(roles,ids,g).length),[67,2,19,17,12,5,12]);
 assert.equal(ids.filter(i=>roles[i].energySource==="小维推荐").length,36);
 assert.equal(ids.filter(i=>roles[i].energySource==="攻略推荐").length,31);
 assert.ok(ids.every(i=>roles[i].energyRecommendedBp>=10000));
 assert.deepEqual([1209,1505,1512,1110,1513].map(i=>roles[i].energyRecommendedBp),[26000,25000,26000,26000,26000]);
 assert.equal(roles[1312].energyRecommendedBp,10750);assert.equal(roles[1206].energyRecommendedBp,25000);
 assert.deepEqual(ids.filter(i=>roles[i].branches?.length===2),[1109,1210,1211,1213,1311,1509]);
 assert.equal(gridMove(2,11,4,'ArrowDown'),6);assert.equal(gridMove(9,11,3,'ArrowDown'),10);assert.equal(gridMove(9,11,3,'ArrowUp'),6);
});
import {visibleRoster} from '../ui/order.ts';
test('Rover cards use real snapshot, lock, favorite or canonical ID in that order',()=>{
  const {roles}=read('data/baseline.json'), ids=Object.keys(roles).map(Number);
  const roster=visibleRoster(ids,[1310],1309,{1309:true,1408:true,1501:true,1502:true});
  assert.equal(ids.length,67);
  assert.equal(roster.cards.length,63);
  assert.equal(new Set(roster.cards.map(id=>roles[id].name)).size,63);
  assert.equal(roster.resolve(1309),1310);
  assert.equal(roster.stars[1310],true);
  assert.deepEqual(roster.family(1502),[1501,1502]);
  assert.equal(roster.resolve(1406),1408);
  assert.equal(roster.resolve(1605),1604);
  assert.equal(visibleRoster(ids,[],1502,{1501:true}).resolve(1501),1502);
});
