import { runDemo } from './page.ts';
import { createDemoTransport } from './transport.ts';

runDemo(document.body, createDemoTransport());
