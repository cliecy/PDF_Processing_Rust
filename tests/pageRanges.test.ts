import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  allPages,
  formatPages,
  moveItem,
  parseOrder,
  parseSelection,
  parseSplit,
  toggleCut,
  type PageRange,
  type Parsed,
} from '../src/lib/pageRanges.ts';

const value = <T>(parsed: Parsed<T>): T => {
  assert.ok(parsed.ok, parsed.ok ? '' : parsed.error);
  return parsed.value;
};
const error = (parsed: Parsed<unknown>): string => {
  assert.ok(!parsed.ok);
  return parsed.error;
};

test('a selection accepts the ways people type page ranges', () => {
  assert.deepEqual(value(parseSelection('1-3, 5', 10)), [1, 2, 3, 5]);
  assert.deepEqual(value(parseSelection('８－９，2、1 至 3', 10)), [1, 2, 3, 8, 9]);
  assert.deepEqual(value(parseSelection('9-', 10)), [9, 10]);
  assert.deepEqual(value(parseSelection('-2', 10)), [1, 2]);
  assert.deepEqual(value(parseSelection('5 - 3, 4', 10)), [3, 4, 5]);
  assert.deepEqual(value(parseSelection(' , ', 10)), []);
});

test('unusable input is explained', () => {
  assert.match(error(parseSelection('1-11', 10)), /第 11 页不存在（共 10 页）/);
  assert.match(error(parseSelection('0', 10)), /第 0 页不存在/);
  assert.match(error(parseSelection('a', 10)), /无法识别“a”/);
  assert.match(error(parseSelection('-', 10)), /无法识别/);
  assert.match(error(parseSelection('1-2-3', 10)), /无法识别/);
});

test('pages are written as short ranges in their order', () => {
  assert.equal(formatPages([1, 2, 3, 5]), '1-3, 5');
  assert.equal(formatPages([5, 1, 2, 4, 3]), '5, 1-2, 4, 3');
  assert.equal(formatPages([]), '');
  for (const order of [[3, 1, 2], [4, 3, 2, 1], [1, 2, 3, 4]]) {
    assert.deepEqual(value(parseOrder(formatPages(order), order.length)), order);
  }
});

test('an order needs every page exactly once', () => {
  assert.deepEqual(value(parseOrder('5-1', 5)), [5, 4, 3, 2, 1]);
  assert.match(error(parseOrder('1-3, 5', 7)), /还缺第 4, 6-7 页/);
  assert.match(error(parseOrder('1-5, 2', 5)), /第 2 页重复出现/);
});

test('files of a split cannot overlap', () => {
  assert.deepEqual(value(parseSplit('1-3, 4-', 9)), [[1, 3], [4, 9]]);
  assert.deepEqual(value(parseSplit('7, 1-2', 9)), [[7, 7], [1, 2]]);
  assert.match(error(parseSplit('1-3, 3-5', 9)), /第 3 页重复出现/);
  assert.match(error(parseSplit('5-3', 9)), /起始页大于结束页/);
});

test('clicking a page cuts there, and clicking again joins', () => {
  const whole: PageRange[] = [[1, 9]];
  const cut = toggleCut(whole, 4);
  assert.deepEqual(cut, [[1, 3], [4, 9]]);
  assert.deepEqual(toggleCut(cut, 7), [[1, 3], [4, 6], [7, 9]]);
  assert.deepEqual(toggleCut(cut, 4), whole);
  assert.deepEqual(toggleCut(whole, 1), whole);
  assert.deepEqual(toggleCut([[1, 2], [6, 9]], 4), [[1, 2], [4, 4], [6, 9]]);
  assert.deepEqual(toggleCut([[1, 2], [6, 9]], 6), [[1, 2], [6, 9]]);
});

test('moving an item never loses one', () => {
  const pages = allPages(4);
  assert.deepEqual(moveItem(pages, 0, 4), [2, 3, 4, 1]);
  assert.deepEqual(moveItem(pages, 3, 0), [4, 1, 2, 3]);
  assert.deepEqual(moveItem(pages, 1, 1), pages);
  assert.deepEqual(moveItem(pages, 1, 2), pages);
});
