type TransformOptions = Parameters<typeof q.transformLink>[2]

import * as q from "../../../packages/quartz/node_modules/@quartz-community/utils/dist/path.js"

export function slugifyFilePath(path:string, exclude:boolean):string {return q.slugifyFilePath(path,exclude)}
export function simplifySlug(path:string):string {return q.simplifySlug(path)}
export function isFullSlug(path:string):boolean {return q.isFullSlug(path)}
export function isSimpleSlug(path:string):boolean {return q.isSimpleSlug(path)}
export function isFilePath(path:string):boolean {return q.isFilePath(path)}
export function isFolderPath(path:string):boolean {return q.isFolderPath(path)}
export function isRelativeURL(path:string):boolean {return q.isRelativeURL(path)}
export function isAbsoluteURL(path:string):boolean {return q.isAbsoluteURL(path)}
export function pathToRoot(path:string):string {return q.pathToRoot(path)}
export function resolveRelative(current:string,target:string):string {return q.resolveRelative(current,target)}
export function joinSegments(parts:string[]):string {return q.joinSegments(...parts)}
export function outputPath(output:string,slug:string,ext:string):string {return q.joinSegments(output,slug+ext)}
export function contentCandidate(path:string, ignored:string[], dotted:boolean):boolean {
  const parts=path.split("/")
  return !parts.some(p=>p.startsWith(".") || !p) &&
    !ignored.some(i=>path===i || path.startsWith(i+"/")) &&
    (!dotted || parts[parts.length-1].includes("."))
}
export function transformInternalLink(target:string):string {return q.transformInternalLink(target)}
export function transformLink(src:string,target:string,strategy:string,slugs:string[]):string {
  return q.transformLink(src,target,{strategy:strategy as TransformOptions["strategy"],allSlugs:slugs})
}
export function linkPathDecodes(target:string):boolean {return q.linkPathDecodes(target)}
