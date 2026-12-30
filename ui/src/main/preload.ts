import { contextBridge, ipcRenderer } from 'electron';
import type { Bridge } from '../shared/types.ts';

const option = (name: string) => process.argv.find((arg) => arg.startsWith(`--${name}=`))?.slice(name.length + 3);

const bridge: Bridge = {
  language: option('rollback-language') === 'fr' ? 'fr' : 'en',
  locale: option('rollback-locale') ?? 'en-US',
  call: (method, params) => ipcRenderer.invoke('call', method, params),
  on: (listener) => void ipcRenderer.on('event', (_, event, data) => listener(event, data)),
  ready: () => ipcRenderer.send('ready'),
  remember: (memory) => ipcRenderer.send('remember', memory),
  showClip: (id) => ipcRenderer.send('show-clip', id),
  showExport: () => ipcRenderer.send('show-export'),
  openInSelfcut: (id) => ipcRenderer.invoke('open-in-selfcut', id),
  showFolder: () => ipcRenderer.send('show-folder'),
  pickFolder: (current) => ipcRenderer.invoke('pick-folder', current),
  startEngine: () => ipcRenderer.send('start-engine'),
  openHelp: () => ipcRenderer.send('open-help'),
};

contextBridge.exposeInMainWorld('rollback', bridge);
