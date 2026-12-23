import assert from 'node:assert/strict';
import { test } from 'node:test';
import { damagedPagesNote } from '../src/lib/damagedPages.ts';

test('damaged pages are only mentioned when there are some', () => {
  assert.equal(damagedPagesNote(0), null);
  assert.equal(damagedPagesNote(2), '另有 2 页已损坏，无法读取');
});
