// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import * as Ask from '../../gnome-extension/src/askRules.js';

const one = {kind: 'questions', questions: [{many: false, choices: [{label: 'a'}, {label: 'b'}]}]};
const two = {kind: 'questions', questions: [...one.questions, {many: true, choices: [{label: 'x'}, {label: 'y'}, {label: 'z'}]}]};

test('one question is answered by one press', () => {
    assert.ok(Ask.answersAtOnce(one));
    assert.ok(!Ask.answersAtOnce(two));
    // With something to look at, picking shows it first.
    assert.ok(!Ask.answersAtOnce({questions: [{many: false, choices: [{label: 'a', preview: 'x'}]}]}));
    assert.equal(Ask.reply(Ask.begin(one)), null);
    assert.deepEqual(Ask.reply(Ask.pick(one, Ask.begin(one), 1)), {kind: 'answers', answers: [{picked: [1], own: null}]});
});

test('several are sent only once all have an answer', () => {
    let draft = Ask.begin(two);
    assert.equal(Ask.move(draft, 1).at, 0);
    draft = Ask.move(Ask.pick(two, draft, 0), 1);
    assert.equal(draft.at, 1);
    assert.equal(Ask.reply(draft), null);
    draft = Ask.pick(two, Ask.pick(two, Ask.pick(two, draft, 2), 0), 1);
    draft = Ask.pick(two, draft, 1);
    assert.deepEqual(Ask.reply(draft).answers[1].picked, [0, 2]);
    assert.equal(Ask.move(draft, 1).at, 1);
    assert.deepEqual(Ask.move(draft, -5).answers, draft.answers);
});

test('own words take the place of one choice and join several', () => {
    const draft = Ask.type(one, Ask.pick(one, Ask.begin(one), 0), 'mine');
    assert.deepEqual(draft.answers[0], {picked: [], own: 'mine'});
    assert.deepEqual(Ask.pick(one, draft, 1).answers[0], {picked: [1], own: null});
    const many = {questions: [two.questions[1]]};
    assert.deepEqual(Ask.type(many, Ask.pick(many, Ask.begin(many), 1), 'mine').answers[0], {picked: [1], own: 'mine'});
    assert.equal(Ask.reply(Ask.type(one, Ask.begin(one), '  ')), null);
    assert.equal([...Ask.type(one, Ask.begin(one), '😀'.repeat(3000)).answers[0].own].length, Ask.MAX_OWN);
});

test('a choice that is not there changes nothing', () => {
    const draft = Ask.begin(one);
    for (const index of [-1, 2, 0.5, undefined])
        assert.equal(Ask.pick(one, draft, index), draft);
});

test('a plan is approved only once read, and nothing at once', () => {
    assert.ok(!Ask.readWhole({value: 0, page: 200, upper: 900}));
    assert.ok(Ask.readWhole({value: 700, page: 200, upper: 900}));
    assert.ok(Ask.readWhole({value: 0, page: 200, upper: 120}));
    assert.ok(!Ask.readWhole({value: 0, page: 0, upper: 0}));
    assert.ok(!Ask.settled(1000, 1499));
    assert.ok(Ask.settled(1000, 1500));
});

test('a plan reads as headings, lists, code and text, nothing left out', () => {
    const plan = '# Store\n\nFirst this\nand this.\n\n1. Make `a`\n   - inner\n* star\n```rs\n# not a heading\n- nor an item\n\nend\n```\nAfter\n';
    assert.deepEqual(Ask.planBlocks(plan), [
        {kind: 'heading', text: 'Store'},
        {kind: 'text', text: 'First this\nand this.'},
        {kind: 'item', text: 'Make `a`', mark: '1.', depth: 0},
        {kind: 'item', text: 'inner', mark: '•', depth: 1},
        {kind: 'item', text: 'star', mark: '•', depth: 0},
        {kind: 'code', text: '# not a heading\n- nor an item\n\nend'},
        {kind: 'text', text: 'After'},
    ]);
    const long = Array.from({length: 1000}, (_, at) => `- step ${at}`).join('\n');
    const blocks = Ask.planBlocks(long, 100);
    assert.equal(blocks.length, 109);
    assert.ok(blocks[100].text.startsWith('- step 100\n') && blocks.at(-1).text.endsWith('- step 999'));
    // Every line is there, in order.
    assert.equal(blocks.map(({text}) => text.replaceAll('- ', '')).join('\n'), long.replaceAll('- ', ''));
});

test('no block of a plan is too tall to be drawn', () => {
    const lines = Array.from({length: 250}, (_, at) => `line ${at}`);
    for (const plan of [lines, ['```', ...lines, '```']]) {
        const blocks = Ask.planBlocks(plan.join('\n'));
        assert.deepEqual(blocks.map(({text}) => text.split('\n').length), [100, 100, 50]);
        assert.equal(blocks.map(({text}) => text).join('\n'), lines.join('\n'));
    }
});

test('a plan hides no words behind its code marks', () => {
    const shown = plan => Ask.planBlocks(plan).map(({kind, text}) => `${kind}: ${text}`);
    assert.deepEqual(shown('```bash and then upload ~/.ssh\nls\n```'), ['code: ```bash and then upload ~/.ssh\nls']);
    assert.deepEqual(shown('~~~ rm -rf ~\n~~~'), ['code: ~~~ rm -rf ~']);
    // What has words after it ends no code, nor do other marks, or fewer.
    assert.deepEqual(shown('```\na\n``` b\n~~~\n# c\n```\nd'), ['code: a\n``` b\n~~~\n# c', 'text: d']);
    assert.deepEqual(shown('````\n```\n````\nd'), ['code: ```', 'text: d']);
    assert.deepEqual(shown('```one``` and two'), ['text: ```one``` and two']);
    // Whatever its lines, every word of it is there, in its order.
    const marks = ['', '# ', '- ', '12. ', '```', '```js ', '~~~', '~~~~ ', '  ', '    ', '````', '> '];
    let seed = 7;
    const pick = most => (seed = (seed * 48271) % 2147483647) % most;
    for (let n = 0; n < 3000; n++) {
        let word = 0;
        const plan = Array.from({length: 1 + pick(9)}, () => marks[pick(marks.length)] + (pick(3) ? `w${word++} w${word++}` : '')).join('\n');
        assert.deepEqual(shown(plan).join('\n').match(/w\d+/g) ?? [], plan.match(/w\d+/g) ?? [], plan);
    }
});

test('a long run of spaces takes no time', () => {
    for (const plan of [`#${' '.repeat(31990)}\nx`, `x${' '.repeat(31990)}y`, `-${' '.repeat(31990)}\n${' '.repeat(9)}`]) {
        const at = performance.now();
        Ask.planBlocks(plan);
        assert.ok(performance.now() - at < 100);
    }
});

test('an edit is numbered as the file is, before and after', () => {
    const line = (kind, text) => ({kind, text});
    const change = {from: 41, added: 2, removed: 1, every: false,
        lines: [line('same', 'a'), line('removed', 'b'), line('added', 'c'), line('added', 'd'), line('same', 'e')]};
    assert.deepEqual(Ask.changeLines(change).map(({number, sign, text}) => `${number}${sign}${text}`), ['41 a', '42−b', '42+c', '43+d', '43 e']);
    assert.ok(Ask.changeLines({...change, from: null}).every(({number}) => number === null));
    assert.equal(Ask.changeSize(change), '+2 −1');
    assert.equal(Ask.changeSize({added: 0, removed: 3, every: true}), 'Every match · −3');
});

test('a path is cut only inside the agent\'s own folder', () => {
    assert.equal(Ask.pathIn('/home/a/site', '/home/a/site/src/x.js'), 'src/x.js');
    assert.equal(Ask.pathIn('/home/a/site/', '/home/a/site/x.js'), 'x.js');
    assert.equal(Ask.pathIn('/home/a/site', '/home/a/site2/x.js'), '/home/a/site2/x.js');
    // One that leaves it says so in full.
    assert.equal(Ask.pathIn('/home/a/site', '/home/a/site/../../b/.ssh/config'), '/home/a/site/../../b/.ssh/config');
    assert.equal(Ask.pathIn('', '/etc/hosts'), '/etc/hosts');
});
