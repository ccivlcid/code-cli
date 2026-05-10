#!/usr/bin/env node
'use strict';

const childProcess = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');

const PACKAGE_ROOT = path.resolve(__dirname, '..');
const PACKAGE_JSON = require(path.join(PACKAGE_ROOT, 'package.json'));
const PACKAGE_NAME = PACKAGE_JSON.name;
const VERSION = PACKAGE_JSON.version;

function main() {
  const [command] = process.argv.slice(2);
  if (command === 'install' || command === 'update') {
    installOrUpdate(command);
    return;
  }

  if (command === '-h' || command === '--help') {
    printUsage(0);
    return;
  }

  if (command) {
    console.error(`Unknown command: ${command}`);
  } else {
    console.error('Direct npx execution is disabled for code-cli.');
  }
  printUsage(1);
}

function installOrUpdate(command) {
  const source = resolveSourceBinary();
  const installDir = resolveInstallDir();
  const target = path.join(installDir, executableName());

  fs.mkdirSync(installDir, { recursive: true });
  replaceFile(source, target);
  if (process.platform !== 'win32') {
    fs.chmodSync(target, 0o755);
  }

  writeInstallManifest(target);

  const action = command === 'update' ? 'Updated' : 'Installed';
  console.log(`${action} code-cli ${VERSION}`);
  console.log(`Binary: ${target}`);
  if (pathContainsDir(installDir)) {
    console.log('Run: code-cli');
  } else {
    console.log(`PATH warning: ${installDir} is not on PATH.`);
    console.log('Add that directory to PATH, open a new terminal, then run: code-cli');
  }
}

function resolveSourceBinary() {
  if (process.env.CODE_CLI_PREBUILT_BINARY) {
    const override = path.resolve(process.env.CODE_CLI_PREBUILT_BINARY);
    if (fs.existsSync(override)) {
      return override;
    }
    throw new Error(`CODE_CLI_PREBUILT_BINARY does not exist: ${override}`);
  }

  const triplet = platformTriplet();
  const root = process.env.CODE_CLI_PREBUILT_ROOT
    ? path.resolve(process.env.CODE_CLI_PREBUILT_ROOT)
    : path.join(PACKAGE_ROOT, 'prebuilt');
  const source = path.join(root, triplet, executableName());
  if (fs.existsSync(source)) {
    return source;
  }

  throw new Error(
    [
      `No prebuilt code-cli binary found for ${triplet}.`,
      `Expected: ${source}`,
      'The npm package must be published with prebuilt binaries before users can install it.'
    ].join('\n')
  );
}

function platformTriplet() {
  const platform = process.platform;
  const arch = process.arch;
  const supported = new Set([
    'win32-x64',
    'win32-arm64',
    'linux-x64',
    'linux-arm64',
    'darwin-x64',
    'darwin-arm64'
  ]);
  const triplet = `${platform}-${arch}`;
  if (!supported.has(triplet)) {
    throw new Error(`Unsupported platform: ${triplet}`);
  }
  return triplet;
}

function executableName() {
  return process.platform === 'win32' ? 'code-cli.exe' : 'code-cli';
}

function resolveInstallDir() {
  if (process.env.CODE_CLI_INSTALL_DIR) {
    return path.resolve(process.env.CODE_CLI_INSTALL_DIR);
  }

  const prefix = npmPrefix();
  if (prefix) {
    return process.platform === 'win32' ? prefix : path.join(prefix, 'bin');
  }

  return path.join(os.homedir(), '.code-cli', 'bin');
}

function npmPrefix() {
  if (process.env.npm_config_prefix) {
    return path.resolve(process.env.npm_config_prefix);
  }

  const npmCommand = process.platform === 'win32' ? 'npm.cmd' : 'npm';
  try {
    return childProcess
      .execFileSync(npmCommand, ['config', 'get', 'prefix'], {
        encoding: 'utf8',
        stdio: ['ignore', 'pipe', 'ignore']
      })
      .trim();
  } catch {
    return '';
  }
}

function replaceFile(source, target) {
  const temp = `${target}.tmp-${process.pid}`;
  fs.copyFileSync(source, temp);
  try {
    fs.rmSync(target, { force: true });
  } catch {
    const old = `${target}.old`;
    fs.rmSync(old, { force: true });
    try {
      fs.renameSync(target, old);
    } catch (error) {
      fs.rmSync(temp, { force: true });
      throw new Error(
        `Cannot replace ${target}. Close all running code-cli instances and retry.\n${error.message}`
      );
    }
  }
  fs.renameSync(temp, target);
}

function writeInstallManifest(binaryPath) {
  const dir = codeCliHome();
  fs.mkdirSync(dir, { recursive: true });
  const manifest = {
    package: PACKAGE_NAME,
    version: VERSION,
    binary: binaryPath,
    installedAt: new Date().toISOString()
  };
  fs.writeFileSync(path.join(dir, 'install.json'), `${JSON.stringify(manifest, null, 2)}\n`);
}

function codeCliHome() {
  if (process.env.CODE_CLI_HOME) {
    return path.resolve(process.env.CODE_CLI_HOME);
  }
  return path.join(os.homedir(), '.code-cli');
}

function pathContainsDir(dir) {
  const pathValue = process.env.PATH || '';
  const normalized = normalizePath(dir);
  return pathValue
    .split(path.delimiter)
    .filter(Boolean)
    .some((entry) => normalizePath(entry) === normalized);
}

function normalizePath(value) {
  const resolved = path.resolve(value).replace(/[\\\/]+$/, '');
  return process.platform === 'win32' ? resolved.toLowerCase() : resolved;
}

function printUsage(exitCode) {
  console.error('');
  console.error('Usage:');
  console.error(`  npx ${PACKAGE_NAME}@latest install`);
  console.error(`  npx ${PACKAGE_NAME}@latest update`);
  console.error('');
  console.error('After install, run:');
  console.error('  code-cli');
  process.exit(exitCode);
}

try {
  main();
} catch (error) {
  console.error(error.message || String(error));
  process.exit(1);
}
