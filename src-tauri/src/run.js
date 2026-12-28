import { pathToFileURL } from 'node:url'

const SIZE = 1920 * 1080 * 3
console.log = console.info = console.debug = console.error

if (typeof WorkerGlobalScope !== 'undefined') {
  let film, on
  self.onmessage = async ({ data }) => {
    if (data.film) {
      film = await import(data.film)
      on = name => !data.off.includes(name)
      return self.postMessage(null)
    }
    await film.draw(data.n, new Uint8Array(data.room), on)
    self.postMessage(data, [data.room])
  }
} else {
  const [path, from, count, copies, ...off] = Deno.args
  const film = pathToFileURL(path).href
  const { parts, draw } = await import(film)
  if (typeof draw !== 'function') throw Error('film.js does not export the function draw')
  console.error('PARTS ' + JSON.stringify(parts))
  const end = +from + +count
  const done = new Map()
  let next = +from, wanted = next, ready
  const start = () => {
    const worker = new Worker(import.meta.url, { type: 'module' })
    const idle = [new ArrayBuffer(SIZE), new ArrayBuffer(SIZE)]
    const feed = () => {
      while (idle.length && next < end) {
        const room = idle.pop()
        worker.postMessage({ n: next++, room }, [room])
      }
    }
    worker.onmessage = ({ data }) => {
      if (!data) return feed()
      done.set(data.n, { bytes: new Uint8Array(data.room), back: () => { idle.push(data.room); feed() } })
      ready?.()
    }
    worker.postMessage({ film, off })
  }
  for (let i = 0; i < Math.min(+copies, +count); i++) start()
  while (wanted < end) {
    const frame = done.get(wanted)
    if (!frame) {
      await new Promise(go => ready = go)
      continue
    }
    done.delete(wanted++)
    for (let at = 0; at < SIZE;) at += await Deno.stdout.write(frame.bytes.subarray(at))
    frame.back()
    if ((wanted - +from) % 24 === 0) console.error('FRAME ' + (wanted - +from))
  }
  Deno.exit(0)
}
