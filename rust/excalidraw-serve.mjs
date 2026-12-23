// Static server for the drawing browser tests. Resolves extensionless routes.
import {readFile} from "node:fs/promises"
import {createServer} from "node:http"
import {extname, join, normalize} from "node:path"

const types = {".html":"text/html", ".js":"text/javascript", ".css":"text/css", ".json":"application/json",
  ".woff2":"font/woff2", ".png":"image/png", ".pdf":"application/pdf", ".wav":"audio/wav", ".webm":"video/webm"}
export async function serve(site) {
  const server = createServer(async (request, response) => {
    const path = normalize(decodeURIComponent(new URL(request.url,"http://localhost").pathname))
    for (const file of path.endsWith("/") ? [path+"index.html"] : [path, path+".html"]) {
      try {
        const body = await readFile(join(site,file))
        response.writeHead(200,{"content-type":types[extname(file)] ?? "application/octet-stream"})
        return response.end(body)
      } catch {}
    }
    response.writeHead(404).end()
  })
  await new Promise(resolve => server.listen(0,"127.0.0.1",resolve))
  return {origin:`http://127.0.0.1:${server.address().port}`, close:() => server.close()}
}
