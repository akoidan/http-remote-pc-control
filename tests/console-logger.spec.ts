import {AsyncLocalStorage} from 'async_hooks';
import {ConsoleLogger, setLogSink} from '../src/app/console-logger';

describe('ConsoleLogger', () => {
  const logger = new ConsoleLogger(new AsyncLocalStorage<Map<string, any>>());

  afterEach(() => {
    setLogSink(null);
    jest.restoreAllMocks();
  });

  it('should write to console by default', () => {
    const info = jest.spyOn(console, 'info').mockImplementation();
    logger.log('hello');
    expect(info).toHaveBeenCalledWith(expect.stringContaining('hello'));
  });

  it('should never touch console when sink is set', () => {
    const spies = (['log', 'info', 'warn', 'error', 'debug'] as const)
      .map(method => jest.spyOn(console, method).mockImplementation());
    const lines: string[] = [];
    setLogSink(text => lines.push(text));

    logger.log('m-log');
    logger.warn('m-warn');
    logger.debug('m-debug');
    logger.verbose('m-verbose');
    logger.error('m-error', 'trace');
    logger.fatal('m-fatal', 'trace');

    spies.forEach(spy => expect(spy).not.toHaveBeenCalled());
    expect(lines).toHaveLength(8);
    lines.forEach(line => expect(line.endsWith('\n')).toBe(true));
  });
});
