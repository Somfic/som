// WebGPU's C API, `webgpu.h` (beside this file), as much of it as the `wgpu` package uses, for a
// program built for the web: on the browser's own WebGPU, `navigator.gpu`.
//
// Set up for each program (see `som.js`), which draws to `options.canvas`. Each WebGPU
// object it holds is a number, its place in its `objects`. What it passes by pointer,
// descriptors above all, is read from its memory with `som.read`, as the program lays it
// out; `ENUMS`, at the end, gives the names WebGPU's JavaScript API gives the numbers
// `webgpu.h` has for them.
//
// What the C API waits for with a callback, an adapter, a device, a buffer mapped, is called
// back from `wgpu_instance_process_events`, which pauses the program until one is done. The
// program pauses at each `wgpu_surface_present` too, until the browser draws the next
// frame: so a loop of frames gives each back to the page.

const UNDEFINED_U32 = 0xffffffff;
const STRLEN = 0xffffffff;
const WHOLE_SIZE = 0xffffffffffffffffn;

const STATUS_SUCCESS = 1;
const REQUEST_ADAPTER_UNAVAILABLE = 3;
const REQUEST_DEVICE_ERROR = 3;
const MAP_ASYNC_ERROR = 3;
const SURFACE_TEXTURE_SUCCESS_OPTIMAL = 1;
const PRESENT_MODE_FIFO = 1;
const ALPHA_MODE_OPAQUE = 1;
const ALPHA_MODE_PREMULTIPLIED = 2;
/// `webgpu.h`'s error types, from what WebGPU throws.
const ERROR_TYPES = { GPUValidationError: 2, GPUOutOfMemoryError: 3, GPUInternalError: 4 };

/// WebGPU's C API for one program (see `som.js`): its own objects, and its canvas,
/// `options.canvas`.
export default function ({ som, options }) {
    // ---- The program's memory ----------------------------------------------------------------

    // The program's structs, read and written as it lays them out (see `som.js`).
    const read = som.read;
    const array = som.array;
    const write = som.write;
    /// A size of `WGPU_WHOLE_SIZE`, which the program gives as a BigInt: `undefined`, the
    /// rest, as WebGPU's JavaScript says it.
    const whole = (size) => (typeof size === 'bigint' ? undefined : size);

    /// `n` 32-bit numbers from `at` on.
    function words(count, at) {
        return count ? Array.from(new Uint32Array(som.memory.buffer, at, count)) : [];
    }

    /// The text of a `WGPUStringView`, or `undefined` for none.
    function text(view) {
        if (!view.data) return undefined;
        if (view.length === STRLEN) return som.text(view.data);
        return new TextDecoder().decode(som.bytes(view.data, view.length));
    }

    /// Calls `use` with a `WGPUStringView` of `message`, in the program's memory while it runs.
    function withMessage(message, use) {
        const bytes = new TextEncoder().encode(message ?? '');
        const at = som.alloc(8 + bytes.length);
        som.bytes(at + 8, bytes.length).set(bytes);
        write('WGPUStringView', at, { data: bytes.length ? at + 8 : 0, length: bytes.length });
        try {
            use(at);
        } finally {
            som.free(at);
        }
    }

    /// Calls back a `…CallbackInfo`'s function with `args`, then its two `userdata`s.
    function callBack(info, ...args) {
        som.call(info.callback, ...args, info.userdata1, info.userdata2);
    }

    // ---- Objects -----------------------------------------------------------------------------

    const objects = [undefined];
    const unused = [];

    /// `object`'s number, for the program to hold.
    function keep(object) {
        const id = unused.pop() ?? objects.length;
        objects[id] = object;
        return id;
    }

    function get(id) {
        return id ? objects[id] : undefined;
    }

    /// What a `wgpu_…_release` does: the program no longer holds it.
    function release(id) {
        if (!id) return;
        objects[id] = undefined;
        unused.push(id);
    }

    /// WebGPU's name for `webgpu.h`'s number `value` of enum `kind`: `undefined` for its
    /// `Undefined`, which leaves WebGPU's default.
    function name(kind, value) {
        return ENUMS[kind][value];
    }

    /// `webgpu.h`'s number for WebGPU's name `text` of enum `kind`.
    function number(kind, text) {
        return Number(Object.keys(ENUMS[kind]).find((k) => ENUMS[kind][k] === text) ?? 0);
    }

    function optional(value) {
        return value === UNDEFINED_U32 ? undefined : value;
    }

    // ---- Waiting -----------------------------------------------------------------------------

    /// What's being waited for: each settles to itself and its callback.
    const pending = new Set();
    /// What's settled and not been called back yet, while the program was paused.
    const settled = new Map();

    /// Calls `done` with what `promise` gives, or `undefined` and why it failed, from
    /// `wgpu_instance_process_events` or the next `wgpu_surface_present`.
    function whenDone(promise, done) {
        const entry = promise.then(
            (value) => [entry, () => done(value)],
            (error) => [entry, () => done(undefined, error)],
        );
        pending.add(entry);
        entry.then(([e, call]) => settled.set(e, call));
    }

    /// Calls back what's settled already, without waiting: whether there was any.
    function callSettled() {
        if (settled.size === 0) return false;
        for (const [entry, call] of [...settled]) {
            settled.delete(entry);
            pending.delete(entry);
            call();
        }
        return true;
    }

    /// Calls back what's settled already; if nothing has, waits for one of what's being
    /// waited for, and calls its callback.
    async function wgpu_instance_process_events(instance) {
        if (callSettled() || pending.size === 0) return;
        const [entry, done] = await Promise.race(pending);
        if (!pending.has(entry)) return;
        pending.delete(entry);
        settled.delete(entry);
        done();
    }

    // ---- Instance, adapter, device -----------------------------------------------------------

    function wgpu_create_instance(descriptor) {
        return keep({});
    }

    /// The program's canvas: the page's, or the one `sdl_create_window` made.
    function wgpu_instance_create_surface(instance, descriptor) {
        const canvas = options.canvas;
        return keep({ canvas, context: canvas.getContext('webgpu') });
    }

    function wgpu_instance_request_adapter(instance, options, info) {
        const o = options ? read('WGPURequestAdapterOptions', options) : {};
        const callback = read('WGPURequestAdapterCallbackInfo', info);
        if (!navigator.gpu) {
            withMessage('this browser has no WebGPU', (m) =>
                callBack(callback, REQUEST_ADAPTER_UNAVAILABLE, 0, m),
            );
            return 0n;
        }
        const asked = navigator.gpu.requestAdapter({ powerPreference: name('PowerPreference', o.power_preference) });
        whenDone(asked, (adapter, error) => {
            const status = adapter ? STATUS_SUCCESS : REQUEST_ADAPTER_UNAVAILABLE;
            withMessage(error?.message ?? (adapter ? '' : 'no GPU adapter'), (m) =>
                callBack(callback, status, adapter ? keep(adapter) : 0, m),
            );
        });
        return 0n;
    }

    function wgpu_adapter_has_feature(adapter, feature) {
        return get(adapter).features.has(name('FeatureName', feature)) ? 1 : 0;
    }

    function wgpu_adapter_request_device(adapter, descriptor, info) {
        const d = descriptor ? read('WGPUDeviceDescriptor', descriptor) : undefined;
        const callback = read('WGPURequestDeviceCallbackInfo', info);
        const features = d ? words(d.required_feature_count, d.required_features) : [];
        const asked = get(adapter).requestDevice({
            requiredFeatures: features.map((f) => name('FeatureName', f)).filter(Boolean),
        });
        whenDone(asked, (device, error) => {
            if (!device) {
                withMessage(error?.message, (m) => callBack(callback, REQUEST_DEVICE_ERROR, 0, m));
                return;
            }
            const onError = d?.uncaptured_error_callback_info;
            device.addEventListener('uncapturederror', (event) => {
                if (!onError?.callback) {
                    console.error(event.error.message);
                    return;
                }
                const type = ERROR_TYPES[event.error.constructor.name] ?? 5;
                withMessage(event.error.message, (m) => callBack(onError, 0, type, m));
            });
            withMessage('', (m) => callBack(callback, STATUS_SUCCESS, keep(device), m));
        });
        return 0n;
    }

    function wgpu_device_has_feature(device, feature) {
        return get(device).features.has(name('FeatureName', feature)) ? 1 : 0;
    }

    function wgpu_device_get_queue(device) {
        return keep(get(device).queue);
    }

    /// WebGPU's timestamps are in nanoseconds.
    function wgpuQueueGetTimestampPeriod(queue) {
        return 1;
    }

    // ---- Surface -----------------------------------------------------------------------------

    function wgpu_surface_get_capabilities(surface, adapter, capabilities) {
        const preferred = number('TextureFormat', navigator.gpu.getPreferredCanvasFormat());
        const list = (values) => {
            const at = som.alloc(4 * values.length);
            new Uint32Array(som.memory.buffer, at, values.length).set(values);
            return at;
        };
        write('WGPUSurfaceCapabilities', capabilities, {
            usages: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_SRC | GPUTextureUsage.COPY_DST
                | GPUTextureUsage.TEXTURE_BINDING,
            format_count: 1,
            formats: list([preferred]),
            present_mode_count: 1,
            present_modes: list([PRESENT_MODE_FIFO]),
            alpha_mode_count: 2,
            alpha_modes: list([ALPHA_MODE_OPAQUE, ALPHA_MODE_PREMULTIPLIED]),
        });
        return STATUS_SUCCESS;
    }

    function wgpu_surface_configure(surface, configuration) {
        const c = read('WGPUSurfaceConfiguration', configuration);
        const { canvas, context } = get(surface);
        canvas.width = c.width;
        canvas.height = c.height;
        context.configure({
            device: get(c.device),
            format: name('TextureFormat', c.format),
            usage: c.usage,
            alphaMode: c.alpha_mode === ALPHA_MODE_PREMULTIPLIED ? 'premultiplied' : 'opaque',
        });
    }

    function wgpu_surface_get_current_texture(surface, into) {
        const texture = get(surface).context.getCurrentTexture();
        write('WGPUSurfaceTexture', into, { texture: keep(texture), status: SURFACE_TEXTURE_SUCCESS_OPTIMAL });
    }

    /// The browser shows what's drawn once the program gives it the page back: until it draws
    /// the next frame.
    async function wgpu_surface_present(surface) {
        await new Promise((drawn) => requestAnimationFrame(drawn));
        // What settled meanwhile, a buffer mapped for `gpu.take`, is called back now: `take`
        // doesn't wait, so it doesn't call `wgpu_instance_process_events`.
        callSettled();
        return STATUS_SUCCESS;
    }

    // ---- Textures, buffers -------------------------------------------------------------------

    function wgpu_device_create_texture(device, descriptor) {
        const d = read('WGPUTextureDescriptor', descriptor);
        return keep(get(device).createTexture({
            label: text(d.label),
            usage: d.usage,
            dimension: name('TextureDimension', d.dimension),
            size: { width: d.size.width, height: d.size.height, depthOrArrayLayers: d.size.depth_or_array_layers },
            format: name('TextureFormat', d.format),
            mipLevelCount: d.mip_level_count,
            sampleCount: d.sample_count,
            viewFormats: words(d.view_format_count, d.view_formats).map((f) => name('TextureFormat', f)),
        }));
    }

    function wgpu_texture_create_view(texture, descriptor) {
        if (!descriptor) return keep(get(texture).createView());
        const d = read('WGPUTextureViewDescriptor', descriptor);
        return keep(get(texture).createView({
            label: text(d.label),
            format: name('TextureFormat', d.format),
            dimension: name('TextureViewDimension', d.dimension),
            baseMipLevel: d.base_mip_level,
            mipLevelCount: optional(d.mip_level_count),
            baseArrayLayer: d.base_array_layer,
            arrayLayerCount: optional(d.array_layer_count),
            aspect: name('TextureAspect', d.aspect),
            usage: d.usage || undefined,
        }));
    }

    function wgpu_queue_write_texture(queue, destination, data, size, dataLayout, extent) {
        const to = read('WGPUTexelCopyTextureInfo', destination);
        const l = read('WGPUTexelCopyBufferLayout', dataLayout);
        const e = read('WGPUExtent3D', extent);
        get(queue).writeTexture(
            {
                texture: get(to.texture),
                mipLevel: to.mip_level,
                origin: { x: to.origin.x, y: to.origin.y, z: to.origin.z },
                aspect: name('TextureAspect', to.aspect),
            },
            som.bytes(data, size),
            { offset: l.offset, bytesPerRow: optional(l.bytes_per_row), rowsPerImage: optional(l.rows_per_image) },
            { width: e.width, height: e.height, depthOrArrayLayers: e.depth_or_array_layers },
        );
    }

    function wgpu_device_create_buffer(device, descriptor) {
        const d = read('WGPUBufferDescriptor', descriptor);
        return keep(get(device).createBuffer({
            label: text(d.label),
            usage: d.usage,
            size: d.size,
            mappedAtCreation: !!d.mapped_at_creation,
        }));
    }

    function wgpu_queue_write_buffer(queue, buffer, offset, data, size) {
        get(queue).writeBuffer(get(buffer), Number(offset), som.memory.buffer, data, size);
    }

    /// The copies of mapped ranges given to the program, by buffer: freed when it's unmapped.
    const mappedCopies = new Map();

    function wgpu_buffer_map_async(buffer, mode, offset, size, info) {
        const callback = read('WGPUBufferMapCallbackInfo', info);
        const mapping = get(buffer).mapAsync(Number(mode), offset, size === STRLEN ? undefined : size);
        whenDone(mapping, (_, error) => {
            withMessage(error?.message, (m) => callBack(callback, error ? MAP_ASYNC_ERROR : STATUS_SUCCESS, m));
        });
        return 0n;
    }

    /// A copy of the range, in the program's memory: WebGPU's mapped memory isn't in it.
    function wgpu_buffer_get_const_mapped_range(buffer, offset, size) {
        const range = new Uint8Array(get(buffer).getMappedRange(offset, size === STRLEN ? undefined : size));
        const at = som.alloc(range.length);
        som.bytes(at, range.length).set(range);
        const copies = mappedCopies.get(buffer) ?? [];
        copies.push(at);
        mappedCopies.set(buffer, copies);
        return at;
    }

    function wgpu_buffer_unmap(buffer) {
        get(buffer).unmap();
        for (const at of mappedCopies.get(buffer) ?? []) som.free(at);
        mappedCopies.delete(buffer);
    }

    function wgpu_device_create_query_set(device, descriptor) {
        const d = read('WGPUQuerySetDescriptor', descriptor);
        return keep(get(device).createQuerySet({ label: text(d.label), type: name('QueryType', d.type_), count: d.count }));
    }


    // ---- Bindings, shaders, pipelines --------------------------------------------------------

    function wgpu_device_create_bind_group_layout(device, descriptor) {
        const d = read('WGPUBindGroupLayoutDescriptor', descriptor);
        const entries = array('WGPUBindGroupLayoutEntry', d.entry_count, d.entries).map((e) => {
            const entry = { binding: e.binding, visibility: e.visibility };
            if (e.buffer.type_) {
                entry.buffer = {
                    type: name('BufferBindingType', e.buffer.type_),
                    hasDynamicOffset: !!e.buffer.has_dynamic_offset,
                    minBindingSize: e.buffer.min_binding_size,
                };
            }
            if (e.sampler.type_) entry.sampler = { type: name('SamplerBindingType', e.sampler.type_) };
            if (e.texture.sample_type) {
                entry.texture = {
                    sampleType: name('TextureSampleType', e.texture.sample_type),
                    viewDimension: name('TextureViewDimension', e.texture.view_dimension),
                    multisampled: !!e.texture.multisampled,
                };
            }
            if (e.storage_texture.access) {
                entry.storageTexture = {
                    access: name('StorageTextureAccess', e.storage_texture.access),
                    format: name('TextureFormat', e.storage_texture.format),
                    viewDimension: name('TextureViewDimension', e.storage_texture.view_dimension),
                };
            }
            return entry;
        });
        return keep(get(device).createBindGroupLayout({ label: text(d.label), entries }));
    }

    function wgpu_device_create_pipeline_layout(device, descriptor) {
        const d = read('WGPUPipelineLayoutDescriptor', descriptor);
        return keep(get(device).createPipelineLayout({
            label: text(d.label),
            bindGroupLayouts: words(d.bind_group_layout_count, d.bind_group_layouts).map(get),
        }));
    }

    function wgpu_device_create_sampler(device, descriptor) {
        const d = descriptor ? read('WGPUSamplerDescriptor', descriptor) : undefined;
        if (!d) return keep(get(device).createSampler());
        return keep(get(device).createSampler({
            label: text(d.label),
            addressModeU: name('AddressMode', d.address_mode_u),
            addressModeV: name('AddressMode', d.address_mode_v),
            addressModeW: name('AddressMode', d.address_mode_w),
            magFilter: name('FilterMode', d.mag_filter),
            minFilter: name('FilterMode', d.min_filter),
            mipmapFilter: name('MipmapFilterMode', d.mipmap_filter),
            lodMinClamp: d.lod_min_clamp,
            lodMaxClamp: d.lod_max_clamp,
            compare: name('CompareFunction', d.compare),
            maxAnisotropy: d.max_anisotropy || 1,
        }));
    }

    function wgpu_device_create_bind_group(device, descriptor) {
        const d = read('WGPUBindGroupDescriptor', descriptor);
        const entries = array('WGPUBindGroupEntry', d.entry_count, d.entries).map((e) => ({
            binding: e.binding,
            resource: e.buffer
                ? { buffer: get(e.buffer), offset: e.offset, size: whole(e.size) }
                : get(e.sampler) ?? get(e.texture_view),
        }));
        return keep(get(device).createBindGroup({ label: text(d.label), layout: get(d.layout), entries }));
    }

    /// The WGSL in a shader module descriptor's chain.
    function wgpu_device_create_shader_module(device, descriptor) {
        const d = read('WGPUShaderModuleDescriptor', descriptor);
        const source = read('WGPUShaderSourceWGSL', d.next_in_chain);
        return keep(get(device).createShaderModule({ label: text(d.label), code: text(source.code) }));
    }

    /// A programmable stage's module, entry point and constants.
    function stage(s) {
        const constants = {};
        for (const c of array('WGPUConstantEntry', s.constant_count, s.constants)) constants[text(c.key)] = c.value;
        return { module: get(s.module), entryPoint: text(s.entry_point), constants };
    }

    function blendComponent(c) {
        return { operation: name('BlendOperation', c.operation), srcFactor: name('BlendFactor', c.src_factor), dstFactor: name('BlendFactor', c.dst_factor) };
    }

    function stencilFace(s) {
        return {
            compare: name('CompareFunction', s.compare),
            failOp: name('StencilOperation', s.fail_op),
            depthFailOp: name('StencilOperation', s.depth_fail_op),
            passOp: name('StencilOperation', s.pass_op),
        };
    }

    function wgpu_device_create_render_pipeline(device, descriptor) {
        const d = read('WGPURenderPipelineDescriptor', descriptor);
        const v = d.vertex;
        const pipeline = {
            label: text(d.label),
            layout: get(d.layout) ?? 'auto',
            vertex: {
                ...stage(v),
                buffers: array('WGPUVertexBufferLayout', v.buffer_count, v.buffers).map((b) => ({
                    stepMode: name('VertexStepMode', b.step_mode),
                    arrayStride: b.array_stride,
                    attributes: array('WGPUVertexAttribute', b.attribute_count, b.attributes).map((a) => ({
                        format: name('VertexFormat', a.format),
                        offset: a.offset,
                        shaderLocation: a.shader_location,
                    })),
                })),
            },
            primitive: {
                topology: name('PrimitiveTopology', d.primitive.topology),
                stripIndexFormat: name('IndexFormat', d.primitive.strip_index_format),
                frontFace: name('FrontFace', d.primitive.front_face),
                cullMode: name('CullMode', d.primitive.cull_mode),
                unclippedDepth: !!d.primitive.unclipped_depth,
            },
            multisample: {
                count: d.multisample.count,
                mask: d.multisample.mask,
                alphaToCoverageEnabled: !!d.multisample.alpha_to_coverage_enabled,
            },
        };
        if (d.depth_stencil) {
            const s = read('WGPUDepthStencilState', d.depth_stencil);
            pipeline.depthStencil = {
                format: name('TextureFormat', s.format),
                depthWriteEnabled: s.depth_write_enabled === 2 ? undefined : s.depth_write_enabled === 1,
                depthCompare: name('CompareFunction', s.depth_compare),
                stencilFront: stencilFace(s.stencil_front),
                stencilBack: stencilFace(s.stencil_back),
                stencilReadMask: s.stencil_read_mask,
                stencilWriteMask: s.stencil_write_mask,
                depthBias: s.depth_bias,
                depthBiasSlopeScale: s.depth_bias_slope_scale,
                depthBiasClamp: s.depth_bias_clamp,
            };
        }
        if (d.fragment) {
            const f = read('WGPUFragmentState', d.fragment);
            pipeline.fragment = {
                ...stage(f),
                targets: array('WGPUColorTargetState', f.target_count, f.targets).map((t) => {
                    const blend = t.blend ? read('WGPUBlendState', t.blend) : undefined;
                    return {
                        format: name('TextureFormat', t.format),
                        blend: blend && { color: blendComponent(blend.color), alpha: blendComponent(blend.alpha) },
                        writeMask: t.write_mask,
                    };
                }),
            };
        }
        return keep(get(device).createRenderPipeline(pipeline));
    }

    function wgpu_device_create_compute_pipeline(device, descriptor) {
        const d = read('WGPUComputePipelineDescriptor', descriptor);
        return keep(get(device).createComputePipeline({
            label: text(d.label),
            layout: get(d.layout) ?? 'auto',
            compute: stage(d.compute),
        }));
    }

    // ---- Commands ----------------------------------------------------------------------------

    function wgpu_device_create_command_encoder(device, descriptor) {
        return keep(get(device).createCommandEncoder());
    }

    function wgpu_command_encoder_finish(encoder, descriptor) {
        return keep(get(encoder).finish());
    }

    function wgpu_queue_submit(queue, count, commands) {
        get(queue).submit(words(count, commands).map(get));
    }

    function wgpu_command_encoder_copy_buffer_to_buffer(encoder, from, fromOffset, to, toOffset, size) {
        get(encoder).copyBufferToBuffer(get(from), Number(fromOffset), get(to), Number(toOffset), Number(size));
    }

    function wgpu_command_encoder_clear_buffer(encoder, buffer, offset, size) {
        get(encoder).clearBuffer(get(buffer), Number(offset), size === WHOLE_SIZE ? undefined : Number(size));
    }

    function wgpu_command_encoder_resolve_query_set(encoder, querySet, first, count, into, offset) {
        get(encoder).resolveQuerySet(get(querySet), first, count, get(into), Number(offset));
    }

    /// WebGPU has no timestamps outside a pass (a `Span` is never made, as the feature is not there): this is only so
    /// that what imports it links.
    function wgpu_command_encoder_write_timestamp(encoder, querySet, index) {}

    function timestampWrites(at) {
        if (!at) return undefined;
        const w = read('WGPUPassTimestampWrites', at);
        return {
            querySet: get(w.query_set),
            beginningOfPassWriteIndex: optional(w.beginning_of_pass_write_index),
            endOfPassWriteIndex: optional(w.end_of_pass_write_index),
        };
    }

    function wgpu_command_encoder_begin_render_pass(encoder, descriptor) {
        const d = read('WGPURenderPassDescriptor', descriptor);
        const pass = {
            label: text(d.label),
            colorAttachments: array('WGPURenderPassColorAttachment', d.color_attachment_count, d.color_attachments).map((c) => ({
                view: get(c.view),
                depthSlice: optional(c.depth_slice),
                resolveTarget: get(c.resolve_target),
                loadOp: name('LoadOp', c.load_op),
                storeOp: name('StoreOp', c.store_op),
                clearValue: c.clear_value,
            })),
            occlusionQuerySet: get(d.occlusion_query_set),
            timestampWrites: timestampWrites(d.timestamp_writes),
        };
        if (d.depth_stencil_attachment) {
            const s = read('WGPURenderPassDepthStencilAttachment', d.depth_stencil_attachment);
            pass.depthStencilAttachment = {
                view: get(s.view),
                depthLoadOp: name('LoadOp', s.depth_load_op),
                depthStoreOp: name('StoreOp', s.depth_store_op),
                depthClearValue: s.depth_clear_value,
                depthReadOnly: !!s.depth_read_only,
                stencilLoadOp: name('LoadOp', s.stencil_load_op),
                stencilStoreOp: name('StoreOp', s.stencil_store_op),
                stencilClearValue: s.stencil_clear_value,
                stencilReadOnly: !!s.stencil_read_only,
            };
        }
        return keep(get(encoder).beginRenderPass(pass));
    }

    function wgpu_render_pass_encoder_set_pipeline(pass, pipeline) {
        get(pass).setPipeline(get(pipeline));
    }

    function wgpu_render_pass_encoder_set_bind_group(pass, index, group, count, offsets) {
        get(pass).setBindGroup(index, get(group), words(count, offsets));
    }

    function wgpu_render_pass_encoder_set_viewport(pass, x, y, width, height, near, far) {
        get(pass).setViewport(x, y, width, height, near, far);
    }

    function wgpu_render_pass_encoder_set_scissor_rect(pass, x, y, width, height) {
        get(pass).setScissorRect(x, y, width, height);
    }

    function wgpu_render_pass_encoder_set_vertex_buffer(pass, slot, buffer, offset, size) {
        get(pass).setVertexBuffer(slot, get(buffer), Number(offset), size === WHOLE_SIZE ? undefined : Number(size));
    }

    function wgpu_render_pass_encoder_set_index_buffer(pass, buffer, format, offset, size) {
        get(pass).setIndexBuffer(get(buffer), name('IndexFormat', format), Number(offset), size === WHOLE_SIZE ? undefined : Number(size));
    }

    function wgpu_render_pass_encoder_draw(pass, vertices, instances, firstVertex, firstInstance) {
        get(pass).draw(vertices, instances, firstVertex, firstInstance);
    }

    function wgpu_render_pass_encoder_draw_indexed(pass, indices, instances, firstIndex, baseVertex, firstInstance) {
        get(pass).drawIndexed(indices, instances, firstIndex, baseVertex, firstInstance);
    }

    function wgpu_render_pass_encoder_draw_indexed_indirect(pass, buffer, offset) {
        get(pass).drawIndexedIndirect(get(buffer), Number(offset));
    }

    function wgpu_render_pass_encoder_end(pass) {
        get(pass).end();
    }

    function wgpu_command_encoder_begin_compute_pass(encoder, descriptor) {
        const d = descriptor ? read('WGPUComputePassDescriptor', descriptor) : { label: {} };
        return keep(get(encoder).beginComputePass({ label: text(d.label), timestampWrites: timestampWrites(d.timestamp_writes) }));
    }

    function wgpu_compute_pass_encoder_set_pipeline(pass, pipeline) {
        get(pass).setPipeline(get(pipeline));
    }

    function wgpu_compute_pass_encoder_set_bind_group(pass, index, group, count, offsets) {
        get(pass).setBindGroup(index, get(group), words(count, offsets));
    }

    function wgpu_compute_pass_encoder_dispatch_workgroups(pass, x, y, z) {
        get(pass).dispatchWorkgroups(x, y, z);
    }

    function wgpu_compute_pass_encoder_end(pass) {
        get(pass).end();
    }

    return {
        wgpu_instance_process_events,
        wgpu_create_instance,
        wgpu_instance_create_surface,
        wgpu_instance_request_adapter,
        wgpu_adapter_has_feature,
        wgpu_adapter_request_device,
        wgpu_device_has_feature,
        wgpu_device_get_queue,
        wgpuQueueGetTimestampPeriod,
        wgpu_surface_get_capabilities,
        wgpu_surface_configure,
        wgpu_surface_get_current_texture,
        wgpu_surface_present,
        wgpu_device_create_texture,
        wgpu_texture_create_view,
        wgpu_queue_write_texture,
        wgpu_device_create_buffer,
        wgpu_queue_write_buffer,
        wgpu_buffer_map_async,
        wgpu_buffer_get_const_mapped_range,
        wgpu_buffer_unmap,
        wgpu_device_create_query_set,
        wgpu_device_create_bind_group_layout,
        wgpu_device_create_pipeline_layout,
        wgpu_device_create_sampler,
        wgpu_device_create_bind_group,
        wgpu_device_create_shader_module,
        wgpu_device_create_render_pipeline,
        wgpu_device_create_compute_pipeline,
        wgpu_device_create_command_encoder,
        wgpu_command_encoder_finish,
        wgpu_queue_submit,
        wgpu_command_encoder_copy_buffer_to_buffer,
        wgpu_command_encoder_clear_buffer,
        wgpu_command_encoder_resolve_query_set,
        wgpu_command_encoder_write_timestamp,
        wgpu_command_encoder_begin_render_pass,
        wgpu_render_pass_encoder_set_pipeline,
        wgpu_render_pass_encoder_set_bind_group,
        wgpu_render_pass_encoder_set_viewport,
        wgpu_render_pass_encoder_set_scissor_rect,
        wgpu_render_pass_encoder_set_vertex_buffer,
        wgpu_render_pass_encoder_set_index_buffer,
        wgpu_render_pass_encoder_draw,
        wgpu_render_pass_encoder_draw_indexed,
        wgpu_render_pass_encoder_draw_indexed_indirect,
        wgpu_render_pass_encoder_end,
        wgpu_command_encoder_begin_compute_pass,
        wgpu_compute_pass_encoder_set_pipeline,
        wgpu_compute_pass_encoder_set_bind_group,
        wgpu_compute_pass_encoder_dispatch_workgroups,
        wgpu_compute_pass_encoder_end,
        wgpu_texture_release: release,
        wgpu_texture_view_release: release,
        wgpu_buffer_release: release,
        wgpu_bind_group_release: release,
        wgpu_command_encoder_release: release,
        wgpu_command_buffer_release: release,
        wgpu_render_pass_encoder_release: release,
        wgpu_compute_pass_encoder_release: release,
    };
}

// ---- What `webgpu.h` says ----------------------------------------------------------------

/// WebGPU's names for the numbers of the enums it takes, by `webgpu.h`'s name for each.
const ENUMS = {
    TextureFormat: { 1: 'r8unorm', 2: 'r8snorm', 3: 'r8uint', 4: 'r8sint', 5: 'r16unorm', 6: 'r16snorm', 7: 'r16uint', 8: 'r16sint', 9: 'r16float', 10: 'rg8unorm', 11: 'rg8snorm', 12: 'rg8uint', 13: 'rg8sint', 14: 'r32float', 15: 'r32uint', 16: 'r32sint', 17: 'rg16unorm', 18: 'rg16snorm', 19: 'rg16uint', 20: 'rg16sint', 21: 'rg16float', 22: 'rgba8unorm', 23: 'rgba8unorm-srgb', 24: 'rgba8snorm', 25: 'rgba8uint', 26: 'rgba8sint', 27: 'bgra8unorm', 28: 'bgra8unorm-srgb', 29: 'rgb10a2uint', 30: 'rgb10a2unorm', 31: 'rg11b10ufloat', 32: 'rgb9e5ufloat', 33: 'rg32float', 34: 'rg32uint', 35: 'rg32sint', 36: 'rgba16unorm', 37: 'rgba16snorm', 38: 'rgba16uint', 39: 'rgba16sint', 40: 'rgba16float', 41: 'rgba32float', 42: 'rgba32uint', 43: 'rgba32sint', 44: 'stencil8', 45: 'depth16unorm', 46: 'depth24plus', 47: 'depth24plus-stencil8', 48: 'depth32float', 49: 'depth32float-stencil8' },
    VertexFormat: { 1: 'uint8', 2: 'uint8x2', 3: 'uint8x4', 4: 'sint8', 5: 'sint8x2', 6: 'sint8x4', 7: 'unorm8', 8: 'unorm8x2', 9: 'unorm8x4', 10: 'snorm8', 11: 'snorm8x2', 12: 'snorm8x4', 13: 'uint16', 14: 'uint16x2', 15: 'uint16x4', 16: 'sint16', 17: 'sint16x2', 18: 'sint16x4', 19: 'unorm16', 20: 'unorm16x2', 21: 'unorm16x4', 22: 'snorm16', 23: 'snorm16x2', 24: 'snorm16x4', 25: 'float16', 26: 'float16x2', 27: 'float16x4', 28: 'float32', 29: 'float32x2', 30: 'float32x3', 31: 'float32x4', 32: 'uint32', 33: 'uint32x2', 34: 'uint32x3', 35: 'uint32x4', 36: 'sint32', 37: 'sint32x2', 38: 'sint32x3', 39: 'sint32x4', 40: 'unorm10-10-10-2', 41: 'unorm8x4-bgra' },
    PrimitiveTopology: { 1: 'point-list', 2: 'line-list', 3: 'line-strip', 4: 'triangle-list', 5: 'triangle-strip' },
    IndexFormat: { 1: 'uint16', 2: 'uint32' },
    FrontFace: { 1: 'ccw', 2: 'cw' },
    CullMode: { 1: 'none', 2: 'front', 3: 'back' },
    CompareFunction: { 1: 'never', 2: 'less', 3: 'equal', 4: 'less-equal', 5: 'greater', 6: 'not-equal', 7: 'greater-equal', 8: 'always' },
    BlendFactor: { 1: 'zero', 2: 'one', 3: 'src', 4: 'one-minus-src', 5: 'src-alpha', 6: 'one-minus-src-alpha', 7: 'dst', 8: 'one-minus-dst', 9: 'dst-alpha', 10: 'one-minus-dst-alpha', 11: 'src-alpha-saturated', 12: 'constant', 13: 'one-minus-constant', 14: 'src1', 15: 'one-minus-src1', 16: 'src1-alpha', 17: 'one-minus-src1-alpha' },
    BlendOperation: { 1: 'add', 2: 'subtract', 3: 'reverse-subtract', 4: 'min', 5: 'max' },
    LoadOp: { 1: 'load', 2: 'clear' },
    StoreOp: { 1: 'store', 2: 'discard' },
    AddressMode: { 1: 'clamp-to-edge', 2: 'repeat', 3: 'mirror-repeat' },
    FilterMode: { 1: 'nearest', 2: 'linear' },
    MipmapFilterMode: { 1: 'nearest', 2: 'linear' },
    BufferBindingType: { 2: 'uniform', 3: 'storage', 4: 'read-only-storage' },
    SamplerBindingType: { 2: 'filtering', 3: 'non-filtering', 4: 'comparison' },
    TextureSampleType: { 2: 'float', 3: 'unfilterable-float', 4: 'depth', 5: 'sint', 6: 'uint' },
    TextureViewDimension: { 1: '1d', 2: '2d', 3: '2d-array', 4: 'cube', 5: 'cube-array', 6: '3d' },
    TextureDimension: { 1: '1d', 2: '2d', 3: '3d' },
    TextureAspect: { 1: 'all', 2: 'stencil-only', 3: 'depth-only' },
    StorageTextureAccess: { 2: 'write-only', 3: 'read-only', 4: 'read-write' },
    VertexStepMode: { 1: 'vertex', 2: 'instance' },
    QueryType: { 1: 'occlusion', 2: 'timestamp' },
    CompositeAlphaMode: { 0: 'auto', 1: 'opaque', 2: 'premultiplied', 3: 'unpremultiplied', 4: 'inherit' },
    FeatureName: { 1: 'core-features-and-limits', 2: 'depth-clip-control', 3: 'depth32float-stencil8', 4: 'texture-compression-bc', 5: 'texture-compression-bc-sliced-3d', 6: 'texture-compression-etc2', 7: 'texture-compression-astc', 8: 'texture-compression-astc-sliced-3d', 9: 'timestamp-query', 10: 'indirect-first-instance', 11: 'shader-f16', 12: 'rg11b10ufloat-renderable', 13: 'bgra8unorm-storage', 14: 'float32-filterable', 15: 'float32-blendable', 16: 'clip-distances', 17: 'dual-source-blending', 18: 'subgroups', 19: 'texture-formats-tier1', 20: 'texture-formats-tier2', 21: 'primitive-index', 22: 'texture-component-swizzle' },
    StencilOperation: { 1: 'keep', 2: 'zero', 3: 'replace', 4: 'invert', 5: 'increment-clamp', 6: 'decrement-clamp', 7: 'increment-wrap', 8: 'decrement-wrap' },
    PowerPreference: { 1: 'low-power', 2: 'high-performance' },
};
