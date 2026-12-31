/**
 * Saves how this app answers, the Rust version has to do the same. Nothing is pressed, moved, started or killed:
 * the native module and the process commands are fake.
 *
 * node -r tsconfig-paths/register -r ts-node/register scripts/record-answers.ts
 */
import {writeFileSync} from 'fs';
import {request} from 'http';
import {AddressInfo} from 'net';
import {Test} from '@nestjs/testing';
import {BadRequestException, ServiceUnavailableException} from '@nestjs/common';
import {ZodValidationPipe} from '@anatine/zod-nestjs';
import {AppModule} from '../src/app/app.module';
import {Native} from '../src/native/native-model';
import {ExecuteService} from '../src/process/process-model';
import {OS_INJECT} from '../src/global/global-model';

interface Case {name: string; os: string; method: string; path: string; body?: string; type?: string}

let calls: unknown[] = [];
const fake = (name: string, answer: (...args: any[]) => unknown = (): undefined => undefined) => (...args: unknown[]): unknown => {
  calls.push([name, ...args]);
  return answer(...args);
};
const missing = (id: number, message: string): void => {
  if (id === 999) {
    throw new Error(message);
  }
};
const bounds = {x: 0, y: 0, width: 800, height: 600};
const known = (answer?: unknown) => (wid: number): unknown => {
  missing(wid, 'Window with current id not found');
  return answer;
};
const windowInfo = {wid: 123, pid: 456, path: 'C:\\l2.exe', bounds, opacity: 1, title: 'Тест', parentWid: 0};
const native = {
  path: 'fake',
  isProcessElevated: () => true,
  setWindowActive: fake('setWindowActive', known()),
  getWindowActiveId: fake('getWindowActiveId', () => 123),
  getWindowsByProcessId: fake('getWindowsByProcessId', () => [123, 456]),
  setWindowState: fake('setWindowState', known()),
  getWindowInfo: fake('getWindowInfo', known(windowInfo)),
  setWindowBounds: fake('setWindowBounds', known()),
  setWindowOpacity: fake('setWindowOpacity', known()),
  getMonitors: fake('getMonitors', () => [65537, 65539]),
  getMonitorInfo: fake('getMonitorInfo', (mid: number) => {
    missing(mid, 'Monitor not found');
    return {bounds, workArea: {...bounds, height: 560}, scale: 1.25, isPrimary: true};
  }),
  getProcessInfo: fake('getProcessInfo', (pid: number) => {
    missing(pid, 'OpenProcess failed err=87');
    return {
      pid, parentPid: 1, threadCount: 5, path: 'C:\\l2.exe', isElevated: false,
      memory: {workingSetSize: 1000000, peakWorkingSetSize: 2000000, privateUsage: 500000, pageFileUsage: 750000},
      times: {creationTime: 133000000000000000, kernelTime: 1000, userTime: 2000},
    };
  }),
  typeString: fake('typeString'),
  keyTap: fake('keyTap'),
  keyToggle: fake('keyToggle'),
  setKeyboardLayout: fake('setKeyboardLayout'),
  setMouseButtonToState: fake('setMouseButtonToState'),
  setMousePosition: fake('setMousePosition'),
  getMousePosition: fake('getMousePosition', () => ({x: 100, y: 200})),
};
const notFound = (id: number | string): void => {
  if (id === 'nothing' || id === 999) {
    throw new BadRequestException(`Unable to kill "${id}" since it's not found`);
  }
};
const execute = {
  launchExe: fake('launchExe', async(data: {path: string}) => {
    if (data.path === 'missing') {
      throw new ServiceUnavailableException('Failed to start process: spawn missing ENOENT');
    }
    return Promise.resolve(77);
  }),
  killExeByName: fake('killExeByName', async(name: string) => Promise.resolve(notFound(name))),
  killExeByPid: fake('killExeByPid', async(pid: number) => Promise.resolve(notFound(pid))),
  findPidByName: fake('findPidByName', async(name: string) => Promise.resolve(name === 'nothing' ? [] : [123, 456])),
};

const cases: Case[] = [];
const add = (name: string, method: string, path: string, body?: unknown, more: Partial<Case> = {}): void => {
  const text = body === undefined || typeof body === 'string' ? body : JSON.stringify(body);
  cases.push({name, os: 'win32', method, path, ...text === undefined ? {} : {body: text, type: 'application/json'}, ...more});
};
const press = '/keyboard/key-press';
const type = '/keyboard/type-text';
const human = '/mouse/move-human';
const wid = '/window/by-wid/123';
add('ping', 'GET', '/app/ping');
add('unknown path', 'GET', '/nope');
add('wrong method', 'GET', press);
add('path with a slash at the end', 'GET', '/app/ping/');
add('one key', 'POST', press, {keys: ['f5']});
add('two keys', 'POST', press, {keys: ['a', ',']});
add('held keys', 'POST', press, {keys: ['tab'], holdKeys: ['alt', 'right_shift']});
add('no held keys', 'POST', press, {keys: ['f5'], holdKeys: []});
add('duration', 'POST', press, {keys: ['f5'], duration: 50.5});
add('duration too short', 'POST', press, {keys: ['f5'], duration: 49});
add('duration is a text', 'POST', press, {keys: ['f5'], duration: '60'});
add('duration is null', 'POST', press, {keys: ['f5'], duration: null});
add('keys empty', 'POST', press, {keys: []});
add('keys missing', 'POST', press, {});
add('keys is not a list', 'POST', press, {keys: 'f5'});
add('unknown key', 'POST', press, {keys: ['f5', 'zzz']});
add('unknown field', 'POST', press, {keys: ['f5'], foo: 1});
add('several mistakes', 'POST', press, {keys: [], duration: 1});
add('no body', 'POST', press);
add('empty body', 'POST', press, '');
add('broken json', 'POST', press, '{"keys": [');
add('body is a list', 'POST', press, []);
add('body without a type', 'POST', press, {keys: ['f5']}, {type: ''});
add('body with another type', 'POST', press, {keys: ['f5']}, {type: 'text/plain'});
add('body with a charset', 'POST', press, {keys: ['f5']}, {type: 'application/json; charset=utf-8'});
add('type text', 'POST', type, {text: 'Hi Привет'});
add('type empty text', 'POST', type, {text: ''});
add('type slowly', 'POST', type, {text: 'ab', keyDelay: 5});
add('type slowly with a deviation', 'POST', type, {text: 'ab', keyDelay: 5, keyDelayDeviation: 0.5});
add('text missing', 'POST', type, {});
add('text is a number', 'POST', type, {text: 5});
add('deviation is 0', 'POST', type, {text: 'a', keyDelayDeviation: 0});
add('deviation too big', 'POST', type, {text: 'a', keyDelayDeviation: 1.1});
add('negative delay', 'POST', type, {text: 'a', keyDelay: -1});
add('layout', 'POST', '/keyboard/set-layout', {layout: 'us'});
add('unknown layout', 'POST', '/keyboard/set-layout', {layout: 'xx'});
add('mouse position', 'GET', '/mouse/position');
add('mouse move', 'POST', '/mouse/move', {x: 10, y: 20});
add('mouse move with fractions', 'POST', '/mouse/move', {x: 10.6, y: -20.6});
add('mouse move without y', 'POST', '/mouse/move', {x: 10});
add('mouse move left click', 'POST', '/mouse/move-left-click', {x: 10, y: 20});
add('mouse click', 'POST', '/mouse/click', {button: 'RIGHT'});
add('mouse click without a button', 'POST', '/mouse/click', {});
add('mouse click wrong button', 'POST', '/mouse/click', {button: 'right'});
add('mouse click unknown field', 'POST', '/mouse/click', {button: 'LEFT', x: 1});
add('mouse human', 'POST', human, {x: 400, y: 300});
add('mouse human with everything', 'POST', human, {
  x: 150, y: 900, destinationRandomX: 10, destinationRandomY: 3, delayBetweenIterations: 1,
  pixelsPerIteration: 80, curveIntensity: 1, curveIntensityDeviation: 0.5,
});
add('mouse human nowhere', 'POST', human, {x: 100, y: 200});
add('mouse human too many pixels', 'POST', human, {x: 1, y: 1, pixelsPerIteration: 201});
add('mouse human no pixels', 'POST', human, {x: 1, y: 1, pixelsPerIteration: 0});
add('mouse human delay is a fraction', 'POST', human, {x: 1, y: 1, delayBetweenIterations: 1.5});
add('mouse human delay too long', 'POST', human, {x: 1, y: 1, delayBetweenIterations: 1000});
add('mouse human negative random', 'POST', human, {x: 1, y: 1, destinationRandomX: -1});
add('mouse human curve', 'POST', human, {x: 1, y: 1, curveIntensity: 0.05, curveIntensityDeviation: 0.6});
add('monitors', 'GET', '/monitor');
add('monitors on linux', 'GET', '/monitor', undefined, {os: 'linux'});
add('monitor info', 'GET', '/monitor/65537/info');
add('monitor not found', 'GET', '/monitor/999/info');
add('monitor id is a text', 'GET', '/monitor/abc/info');
add('process info', 'GET', '/process/123');
add('process not found', 'GET', '/process/999');
add('process id is a text', 'GET', '/process/abc');
add('process id is a fraction', 'GET', '/process/1.5');
add('process id is negative', 'GET', '/process/-5');
add('find a process', 'GET', '/process?name=L2');
add('find a process with a space', 'GET', '/process?name=my%20app.exe');
add('find nothing', 'GET', '/process?name=nothing');
add('find without a name', 'GET', '/process');
add('find with an empty name', 'GET', '/process?name=');
add('find with a dangerous name', 'GET', '/process?name=a%27%3Brm');
add('find with one more parameter', 'GET', '/process?name=L2&foo=1');
add('kill by name', 'DELETE', '/process?name=l2.exe');
add('kill nothing by name', 'DELETE', '/process?name=nothing');
add('kill without a name', 'DELETE', '/process');
add('kill by pid', 'DELETE', '/process/123');
add('kill nothing by pid', 'DELETE', '/process/999');
add('kill by a wrong pid', 'DELETE', '/process/abc');
add('launch', 'POST', '/process', {path: 'notepad', arguments: ['a b'], waitTillFinish: true, waitTimeout: 10});
add('launch with defaults', 'POST', '/process', {path: 'notepad'});
add('launch with an unknown field', 'POST', '/process', {path: 'notepad', arguments: [], foo: 1});
add('launch missing program', 'POST', '/process', {path: 'missing', arguments: []});
add('launch without a path', 'POST', '/process', {arguments: []});
add('launch with a wrong argument', 'POST', '/process', {path: 'notepad', arguments: [1]});
add('active window', 'GET', '/window/active');
add('window info', 'GET', wid);
add('window not found', 'GET', '/window/by-wid/999');
add('window id is a text', 'GET', '/window/by-wid/abc');
add('focus', 'POST', `${wid}/focus`);
add('focus with an empty json', 'POST', `${wid}/focus`, {});
add('focus nothing', 'POST', '/window/by-wid/999/focus');
add('focus a wrong id', 'POST', '/window/by-wid/abc/focus');
add('window with everything', 'PATCH', wid, {bounds: {x: -5, y: 1.5, width: 10, height: 20}, state: 'restore', opacity: 0.5});
add('window state', 'PATCH', wid, {state: 'hide'});
add('window opacity 0', 'PATCH', wid, {opacity: 0});
add('window opacity 0 and state', 'PATCH', wid, {opacity: 0, state: 'show'});
add('window opacity too big', 'PATCH', wid, {opacity: 1.1});
add('window without anything', 'PATCH', wid, {});
add('window with half of the bounds', 'PATCH', wid, {bounds: {x: 1, y: 2}});
add('window with unknown bounds', 'PATCH', wid, {bounds: {x: 1, y: 2, width: 3, height: 4, z: 5}});
add('window with a wrong state', 'PATCH', wid, {state: 'close'});
add('change nothing', 'PATCH', '/window/by-wid/999', {state: 'hide'});

async function send(port: number, {method, path, body, type: contentType}: Case): Promise<{status: number; type?: string; body: string}> {
  return new Promise((resolve, reject) => {
    const headers: Record<string, string | number> = {'x-request-id': 'test'};
    if (body !== undefined) {
      headers['content-length'] = Buffer.byteLength(body);
      if (contentType) {
        headers['content-type'] = contentType;
      }
    }
    const req = request({port, host: '127.0.0.1', method, path, headers}, (res) => {
      let text = '';
      res.on('data', (chunk) => text += chunk).on('end', () => {
        resolve({status: res.statusCode!, type: res.headers['content-type'], body: text});
      });
    });
    req.on('error', reject);
    req.end(body);
  });
}

async function main(): Promise<void> {
  const {random} = Math;
  const recorded: unknown[] = [];
  for (const os of ['win32', 'linux']) {
    // Nest makes ids of its modules with it
    Math.random = random;
    const module = await Test.createTestingModule({imports: [AppModule]})
      .overrideProvider(Native).useValue(native)
      .overrideProvider(ExecuteService).useValue(execute)
      .overrideProvider(OS_INJECT).useValue(os)
      .compile();
    const app = module.createNestApplication({logger: false});
    app.useGlobalPipes(new ZodValidationPipe());
    await app.listen(0, '127.0.0.1');
    Math.random = (): number => 0.5;
    const {port} = app.getHttpServer().address() as AddressInfo;
    for (const item of cases.filter(one => one.os === os)) {
      calls = [];
      const answer = await send(port, item);
      if (item.name === 'ping' && answer.status !== 200) {
        throw Error(`The app doesn't work: ${answer.body}`);
      }
      const json = answer.type?.startsWith('application/json') ?? false;
      recorded.push({...item, answer: {...answer, body: json ? JSON.parse(answer.body) : answer.body}, calls});
    }
    await app.close();
  }
  writeFileSync('crates/api/tests/recorded.json', `[\n${recorded.map(one => JSON.stringify(one)).join(',\n')}\n]\n`);
  console.log(`recorded ${recorded.length} of ${cases.length}`);
}

main().catch((e: unknown) => {
  console.error(e);
  process.exit(1);
});
