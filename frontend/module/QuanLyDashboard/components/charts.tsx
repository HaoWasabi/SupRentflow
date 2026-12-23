"use client"

import { useEffect, useRef, useState } from "react"
import { cn } from "@/lib/utils"

/* Biểu đồ SVG nhẹ, không cần thư viện. Mỗi biểu đồ có bảng ẩn cho trình đọc màn hình. */

export function formatVnd(value: number) {
    return new Intl.NumberFormat("vi-VN").format(Math.round(value)) + "đ"
}

/** Rút gọn số tiền cho trục: 1.500.000 -> 1,5tr; 2.000.000.000 -> 2tỷ */
export function compactVnd(value: number, language: string) {
    const vi = language === "vi"
    const abs = Math.abs(value)
    const fmt = (n: number) => n.toLocaleString(vi ? "vi-VN" : "en-US", { maximumFractionDigits: 1 })
    if (abs >= 1e9) return fmt(value / 1e9) + (vi ? " tỷ" : "B")
    if (abs >= 1e6) return fmt(value / 1e6) + (vi ? " tr" : "M")
    if (abs >= 1e3) return fmt(value / 1e3) + (vi ? "k" : "K")
    return fmt(value)
}

/** Làm tròn giá trị lớn nhất lên số "đẹp" để chia trục. */
function niceMax(v: number) {
    if (v <= 0) return 1
    const exp = Math.pow(10, Math.floor(Math.log10(v)))
    const f = v / exp
    const nf = f <= 1 ? 1 : f <= 2 ? 2 : f <= 2.5 ? 2.5 : f <= 5 ? 5 : 10
    return nf * exp
}

export interface BarSeries {
    key: string
    label: string
    /** Lớp màu Tailwind cho fill, ví dụ "fill-blue-500" */
    fillClass: string
    /** Lớp màu nền cho chú thích, ví dụ "bg-blue-500" */
    swatchClass: string
}

interface GroupedBarChartProps {
    title: string
    categories: string[]
    series: BarSeries[]
    /** values[seriesIndex][categoryIndex] */
    values: number[][]
    language: string
    height?: number
}

/** Đo bề rộng thật của phần tử để SVG vẽ đúng pixel (chữ không phóng to/thu nhỏ theo màn hình). */
function useElementWidth<T extends HTMLElement>(fallback: number) {
    const ref = useRef<T>(null)
    const [width, setWidth] = useState(fallback)
    useEffect(() => {
        const el = ref.current
        if (!el) return
        const update = () => setWidth(Math.max(240, Math.floor(el.clientWidth)))
        update()
        const ro = new ResizeObserver(update)
        ro.observe(el)
        return () => ro.disconnect()
    }, [])
    return [ref, width] as const
}

export function GroupedBarChart({ title, categories, series, values, language, height = 280 }: GroupedBarChartProps) {
    const [hover, setHover] = useState<number | null>(null)
    const [containerRef, width] = useElementWidth<HTMLDivElement>(640)
    const pad = { top: 16, right: 12, bottom: 32, left: 56 }
    const innerW = width - pad.left - pad.right
    const innerH = height - pad.top - pad.bottom
    const max = niceMax(Math.max(0, ...values.flat()))
    const ticks = [0, 0.25, 0.5, 0.75, 1].map((t) => t * max)
    const groupW = innerW / Math.max(categories.length, 1)
    const barGap = 4
    const barW = Math.max(6, Math.min(40, (groupW * 0.7 - barGap * (series.length - 1)) / series.length))
    const groupBarsW = barW * series.length + barGap * (series.length - 1)
    const y = (v: number) => pad.top + innerH - (v / max) * innerH

    return (
        <div className="w-full">
            <div className="mb-3 flex flex-wrap items-center gap-4 text-sm text-gray-600">
                {series.map((s) => (
                    <span key={s.key} className="inline-flex items-center gap-2">
                        <span className={cn("h-3 w-3 rounded-sm", s.swatchClass)} aria-hidden="true" />
                        {s.label}
                    </span>
                ))}
            </div>
            <div ref={containerRef} className="relative w-full min-w-0">
                <svg
                    width={width}
                    height={height}
                    viewBox={`0 0 ${width} ${height}`}
                    className="block max-w-full"
                    role="img"
                    aria-label={title}
                    onMouseLeave={() => setHover(null)}
                >
                    {ticks.map((t) => (
                        <g key={t}>
                            <line x1={pad.left} x2={width - pad.right} y1={y(t)} y2={y(t)} className="stroke-gray-200" strokeDasharray={t === 0 ? undefined : "4 4"} />
                            <text x={pad.left - 8} y={y(t)} dy="0.32em" textAnchor="end" className="fill-gray-500 text-[11px]">
                                {compactVnd(t, language)}
                            </text>
                        </g>
                    ))}
                    {categories.map((c, ci) => {
                        const gx = pad.left + groupW * ci + (groupW - groupBarsW) / 2
                        return (
                            <g key={c} onMouseEnter={() => setHover(ci)} onFocus={() => setHover(ci)} onBlur={() => setHover(null)} tabIndex={0} aria-label={`${c}: ${series.map((s, si) => `${s.label} ${formatVnd(values[si][ci])}`).join(", ")}`}>
                                <rect x={pad.left + groupW * ci} y={pad.top} width={groupW} height={innerH} className={hover === ci ? "fill-gray-100" : "fill-transparent"} />
                                {series.map((s, si) => {
                                    const v = values[si][ci]
                                    const h = Math.max(v > 0 ? 2 : 0, (v / max) * innerH)
                                    return (
                                        <rect
                                            key={s.key}
                                            x={gx + si * (barW + barGap)}
                                            y={pad.top + innerH - h}
                                            width={barW}
                                            height={h}
                                            rx={3}
                                            className={s.fillClass}
                                        />
                                    )
                                })}
                                <text x={pad.left + groupW * ci + groupW / 2} y={height - 10} textAnchor="middle" className="fill-gray-600 text-[12px]">
                                    {c}
                                </text>
                            </g>
                        )
                    })}
                </svg>
                {hover !== null && (
                    <div
                        className={cn(
                            "pointer-events-none absolute top-2 z-10 rounded-lg border bg-white px-3 py-2 text-xs shadow-lg",
                            // Giữ tooltip trong khung ở cột đầu và cuối
                            hover === 0 ? "translate-x-0" : hover === categories.length - 1 ? "-translate-x-full" : "-translate-x-1/2"
                        )}
                        style={{ left: `${((pad.left + groupW * hover + groupW / 2) / width) * 100}%` }}
                        aria-hidden="true"
                    >
                        <div className="mb-1 font-semibold text-gray-900">{categories[hover]}</div>
                        {series.map((s, si) => (
                            <div key={s.key} className="flex items-center gap-2 whitespace-nowrap text-gray-700">
                                <span className={cn("h-2 w-2 rounded-sm", s.swatchClass)} />
                                {s.label}: <span className="font-medium">{formatVnd(values[si][hover])}</span>
                            </div>
                        ))}
                    </div>
                )}
            </div>
            <table className="sr-only">
                <caption>{title}</caption>
                <thead>
                    <tr>
                        <th scope="col">{language === "vi" ? "Tháng" : "Month"}</th>
                        {series.map((s) => <th key={s.key} scope="col">{s.label}</th>)}
                    </tr>
                </thead>
                <tbody>
                    {categories.map((c, ci) => (
                        <tr key={c}>
                            <th scope="row">{c}</th>
                            {series.map((s, si) => <td key={s.key}>{formatVnd(values[si][ci])}</td>)}
                        </tr>
                    ))}
                </tbody>
            </table>
        </div>
    )
}

export interface DonutSlice {
    label: string
    value: number
    /** Lớp màu stroke, ví dụ "stroke-emerald-500" */
    strokeClass: string
    swatchClass: string
}

interface DonutChartProps {
    title: string
    slices: DonutSlice[]
    centerLabel: string
    centerValue: string
    emptyText: string
}

export function DonutChart({ title, slices, centerLabel, centerValue, emptyText }: DonutChartProps) {
    const total = slices.reduce((s, x) => s + x.value, 0)
    const r = 42
    const c = 2 * Math.PI * r
    let offset = 0

    return (
        // @container: bố cục theo bề rộng thẻ chứa, không theo màn hình.
        // Thẻ hẹp (< 24rem): biểu đồ ở trên, chú thích ở dưới. Thẻ rộng: đặt cạnh nhau.
        <div className="@container w-full min-w-0">
        <div className="flex flex-col items-center gap-4 @sm:flex-row">
            <div className="relative h-32 w-32 shrink-0 @sm:h-36 @sm:w-36">
                <svg viewBox="0 0 100 100" className="h-full w-full -rotate-90" role="img" aria-label={title}>
                    <circle cx="50" cy="50" r={r} fill="none" strokeWidth="12" className="stroke-gray-100" />
                    {total > 0 && slices.map((s) => {
                        const len = (s.value / total) * c
                        const el = (
                            <circle
                                key={s.label}
                                cx="50" cy="50" r={r} fill="none" strokeWidth="12"
                                className={s.strokeClass}
                                strokeDasharray={`${len} ${c - len}`}
                                strokeDashoffset={-offset}
                            />
                        )
                        offset += len
                        return el
                    })}
                </svg>
                <div className="absolute inset-0 flex flex-col items-center justify-center text-center">
                    <span className="text-2xl font-bold text-gray-900">{centerValue}</span>
                    <span className="text-xs text-gray-600">{centerLabel}</span>
                </div>
            </div>
            {total === 0 ? (
                <p className="text-sm text-gray-600">{emptyText}</p>
            ) : (
                <ul className="w-full min-w-0 flex-1 space-y-2 text-sm">
                    {slices.map((s) => (
                        <li key={s.label} className="flex min-w-0 items-center justify-between gap-2">
                            <span className="inline-flex min-w-0 items-center gap-2 text-gray-700">
                                <span className={cn("h-3 w-3 shrink-0 rounded-sm", s.swatchClass)} aria-hidden="true" />
                                <span className="truncate" title={s.label}>{s.label}</span>
                            </span>
                            <span className="shrink-0 whitespace-nowrap font-medium tabular-nums text-gray-900">
                                {s.value} <span className="text-gray-500">({Math.round((s.value / total) * 100)}%)</span>
                            </span>
                        </li>
                    ))}
                </ul>
            )}
        </div>
        </div>
    )
}
