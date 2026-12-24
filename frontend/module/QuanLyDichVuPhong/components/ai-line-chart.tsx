"use client"

import { useEffect, useRef, useState } from "react"

/* Biểu đồ đường SVG nhẹ: đường thực tế (nét liền), dự đoán (nét đứt), dải tin cậy và cột mốc. */

export interface LineSeries {
    key: string
    label: string
    color: string // mã màu hex
    values: (number | null)[]
    dashed?: boolean
}

interface AiLineChartProps {
    title: string
    categories: string[]
    series: LineSeries[]
    band?: { lower: (number | null)[]; upper: (number | null)[]; color: string }
    /** Chỉ số cột mốc cần đánh dấu bằng đường dọc */
    markerIndex?: number | null
    markerLabel?: string
    format: (v: number) => string
    axisFormat?: (v: number) => string
    height?: number
}

function niceMax(v: number) {
    if (v <= 0) return 1
    const exp = Math.pow(10, Math.floor(Math.log10(v)))
    const f = v / exp
    const nf = f <= 1 ? 1 : f <= 2 ? 2 : f <= 2.5 ? 2.5 : f <= 5 ? 5 : 10
    return nf * exp
}

export default function AiLineChart({
    title, categories, series, band, markerIndex, markerLabel, format, axisFormat, height = 260,
}: AiLineChartProps) {
    const ref = useRef<HTMLDivElement>(null)
    const [width, setWidth] = useState(640)
    const [hover, setHover] = useState<number | null>(null)

    useEffect(() => {
        const el = ref.current
        if (!el) return
        const update = () => setWidth(Math.max(280, Math.floor(el.clientWidth)))
        update()
        const ro = new ResizeObserver(update)
        ro.observe(el)
        return () => ro.disconnect()
    }, [])

    const pad = { top: 16, right: 16, bottom: 32, left: 56 }
    const innerW = width - pad.left - pad.right
    const innerH = height - pad.top - pad.bottom
    const all = [
        ...series.flatMap((s) => s.values),
        ...(band ? band.upper : []),
    ].filter((v): v is number => v !== null && Number.isFinite(v))
    const max = niceMax(Math.max(0, ...all) * 1.05)
    const n = categories.length
    const x = (i: number) => pad.left + (n <= 1 ? innerW / 2 : (innerW * i) / (n - 1))
    const y = (v: number) => pad.top + innerH - (v / max) * innerH
    const ticks = [0, 0.25, 0.5, 0.75, 1].map((t) => t * max)
    const axis = axisFormat ?? format

    // Tách đường thành các đoạn liên tục, bỏ qua điểm null
    const path = (values: (number | null)[]) => {
        let d = ""
        let pen = false
        values.forEach((v, i) => {
            if (v === null || !Number.isFinite(v)) { pen = false; return }
            d += `${pen ? "L" : "M"}${x(i).toFixed(1)},${y(v).toFixed(1)} `
            pen = true
        })
        return d.trim()
    }

    let bandPath = ""
    if (band) {
        const idx = categories.map((_, i) => i).filter((i) => band.lower[i] !== null && band.upper[i] !== null)
        if (idx.length > 1) {
            bandPath =
                idx.map((i, k) => `${k === 0 ? "M" : "L"}${x(i).toFixed(1)},${y(band.upper[i] as number).toFixed(1)}`).join(" ") +
                " " +
                [...idx].reverse().map((i) => `L${x(i).toFixed(1)},${y(band.lower[i] as number).toFixed(1)}`).join(" ") +
                " Z"
        }
    }

    const labelStep = Math.max(1, Math.ceil(n / Math.max(2, Math.floor(innerW / 56))))

    return (
        <div className="w-full">
            <div className="mb-3 flex flex-wrap items-center gap-4 text-sm text-gray-600">
                {series.map((s) => (
                    <span key={s.key} className="inline-flex items-center gap-2">
                        <svg width="22" height="8" aria-hidden="true">
                            <line x1="0" x2="22" y1="4" y2="4" stroke={s.color} strokeWidth="2.5" strokeDasharray={s.dashed ? "5 3" : undefined} />
                        </svg>
                        {s.label}
                    </span>
                ))}
            </div>
            <div ref={ref} className="relative w-full min-w-0">
                <svg width={width} height={height} viewBox={`0 0 ${width} ${height}`} className="block max-w-full" role="img" aria-label={title} onMouseLeave={() => setHover(null)}>
                    {ticks.map((t) => (
                        <g key={t}>
                            <line x1={pad.left} x2={width - pad.right} y1={y(t)} y2={y(t)} className="stroke-gray-200" strokeDasharray={t === 0 ? undefined : "4 4"} />
                            <text x={pad.left - 8} y={y(t)} dy="0.32em" textAnchor="end" className="fill-gray-500 text-[11px]">{axis(t)}</text>
                        </g>
                    ))}
                    {bandPath && <path d={bandPath} fill={band!.color} opacity={0.15} />}
                    {markerIndex !== null && markerIndex !== undefined && markerIndex >= 0 && (
                        <g>
                            <line x1={x(markerIndex)} x2={x(markerIndex)} y1={pad.top} y2={pad.top + innerH} stroke="#dc2626" strokeDasharray="3 3" />
                            {markerLabel && (
                                <text x={x(markerIndex)} y={pad.top + 10} textAnchor={markerIndex > n / 2 ? "end" : "start"} dx={markerIndex > n / 2 ? -4 : 4} className="fill-red-600 text-[11px] font-medium">
                                    {markerLabel}
                                </text>
                            )}
                        </g>
                    )}
                    {series.map((s) => (
                        <path key={s.key} d={path(s.values)} fill="none" stroke={s.color} strokeWidth={2.5} strokeDasharray={s.dashed ? "6 4" : undefined} strokeLinejoin="round" strokeLinecap="round" />
                    ))}
                    {series.map((s) =>
                        s.values.map((v, i) =>
                            v !== null && Number.isFinite(v) && (hover === i || n <= 14) ? (
                                <circle key={`${s.key}-${i}`} cx={x(i)} cy={y(v)} r={hover === i ? 4.5 : 3} fill="#fff" stroke={s.color} strokeWidth={2} />
                            ) : null
                        )
                    )}
                    {categories.map((c, i) => (
                        <g key={c}>
                            <rect x={x(i) - innerW / Math.max(n - 1, 1) / 2} y={pad.top} width={innerW / Math.max(n - 1, 1)} height={innerH} fill="transparent" onMouseEnter={() => setHover(i)} />
                            {i % labelStep === 0 && (
                                <text x={x(i)} y={height - 10} textAnchor="middle" className="fill-gray-600 text-[11px]">{c.slice(2)}</text>
                            )}
                        </g>
                    ))}
                </svg>
                {hover !== null && (
                    <div
                        className="pointer-events-none absolute top-2 z-10 rounded-lg border bg-white px-3 py-2 text-xs shadow-lg"
                        style={{
                            left: `${(x(hover) / width) * 100}%`,
                            transform: hover > n / 2 ? "translateX(-100%)" : "translateX(0)",
                        }}
                        aria-hidden="true"
                    >
                        <div className="mb-1 font-semibold text-gray-900">{categories[hover]}</div>
                        {series.map((s) => {
                            const v = s.values[hover]
                            if (v === null || v === undefined) return null
                            return (
                                <div key={s.key} className="flex items-center gap-2 whitespace-nowrap text-gray-700">
                                    <span className="h-2 w-2 rounded-full" style={{ background: s.color }} />
                                    {s.label}: <span className="font-medium">{format(v)}</span>
                                </div>
                            )
                        })}
                    </div>
                )}
            </div>
            <table className="sr-only">
                <caption>{title}</caption>
                <thead>
                    <tr>
                        <th scope="col">Month</th>
                        {series.map((s) => <th key={s.key} scope="col">{s.label}</th>)}
                    </tr>
                </thead>
                <tbody>
                    {categories.map((c, i) => (
                        <tr key={c}>
                            <th scope="row">{c}</th>
                            {series.map((s) => <td key={s.key}>{s.values[i] === null || s.values[i] === undefined ? "" : format(s.values[i] as number)}</td>)}
                        </tr>
                    ))}
                </tbody>
            </table>
        </div>
    )
}
