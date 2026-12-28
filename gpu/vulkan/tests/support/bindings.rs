//! Dynamic offsets, eight-view heaps and detached recordings on a real driver.
use super::*;
use crate::corpus::{assert_clean, baked_bindings, native, replay, rewrite};
#[path = "../../../wgpu/tests/fixtures/dynamic.rs"]
mod dynamic;

const HEAP: &str = include_str!("heap.wgsl");

fn open() -> VulkanDevice {
    let mut device = native(Capabilities::default());
    let shaders = baked_bindings();
    device
        .register(shaders.into_iter().map(|(_, shader)| shader).collect())
        .unwrap();
    device
}

fn drawn(frame: &Frame, fixture: &str) -> Vec<Reply> {
    let mut device = open();
    let frame = rewrite(frame, &baked_bindings());
    let replies = replay(&mut device, SubmissionId(1), &frame);
    assert_clean(device, fixture);
    replies
}

#[test]
#[ignore = "requires a Vulkan driver"]
fn dynamic_offsets_select_and_reset_each_dispatch_and_draw() {
    dynamic::verify(&drawn(&dynamic::frame(), "dynamic offsets"));
}

#[test]
#[ignore = "requires a Vulkan driver"]
fn a_heap_reaches_each_of_its_eight_views() {
    if !open().supports_texture_heap() {
        eprintln!("NOT RUN: sampled image indexing unavailable");
        return;
    }
    use Command::*;
    let h = |i| Handle::<Texture>::new(i, 1);
    let view = |i| Handle::<TextureView>::new(i, 1);
    let mut bytes = HEAP.as_bytes().to_vec();
    let mut push = |data: &[u8]| {
        let range = ByteRange {
            offset: bytes.len() as u32,
            length: data.len() as u32,
        };
        bytes.extend_from_slice(data);
        range
    };
    let (vertex, color) = (push(b"vertex"), push(b"color"));
    let texture = |width, layers, usage| TextureDesc {
        size: Size { width, height: 1 },
        format: Format::Rgba8Unorm,
        layers,
        samples: SampleCount::One,
        usage,
    };
    let mut commands = vec![CreateShaderModule(
        Handle::new(0, 1),
        ByteRange {
            offset: 0,
            length: HEAP.len() as u32,
        },
        Capabilities(0),
    )];
    for i in 0..8 {
        commands.extend([
            CreateTexture(
                h(i),
                texture(1, 1, TextureUsage::TEXTURE_BINDING | TextureUsage::COPY_DST),
            ),
            CreateTextureView(view(i), h(i)),
            WriteTexture(
                h(i),
                Rect {
                    x: 0,
                    y: 0,
                    width: 1,
                    height: 1,
                },
                push(&[i as u8 + 1, 0, 0, 255]),
                4,
                0,
            ),
        ]);
    }
    commands.extend([
        CreateTexture(
            h(8),
            texture(
                8,
                0,
                TextureUsage::RENDER_ATTACHMENT | TextureUsage::COPY_SRC,
            ),
        ),
        CreateTextureView(view(8), h(8)),
        CreateBindGroupLayout(
            Handle::new(0, 1),
            vec![BindingLayout {
                binding: 0,
                kind: BindingKind::TextureHeap8,
                visibility: Stages::Fragment,
            }],
        ),
        CreateBindGroup(
            Handle::new(0, 1),
            Handle::new(0, 1),
            vec![Binding {
                binding: 0,
                resource: BindingResource::TextureHeap8(std::array::from_fn(|i| view(i as u32))),
            }],
        ),
        CreatePipelineLayout(Handle::new(0, 1), vec![Handle::new(0, 1)]),
        CreateRenderPipeline(
            Handle::new(0, 1),
            PipelineDesc {
                layout: Handle::new(0, 1),
                shader: Handle::new(0, 1),
                vertex_entry: vertex,
                fragment_entry: Some(color),
                vertices: vec![],
                targets: vec![ColorTarget {
                    format: Format::Rgba8Unorm,
                    blend: None,
                    write_mask: 15,
                }],
                depth: None,
                topology: Topology::TriangleList,
                strip_index: None,
                samples: SampleCount::One,
                cull: Cull::None,
                front: FrontFace::Ccw,
            },
        ),
        BeginRenderPass(PassDesc {
            pass: 1,
            colors: vec![ColorAttachment {
                view: view(8),
                resolve: None,
                load: ColorLoad::Clear([Scalar::new(0.); 4]),
                store: Store::Store,
            }],
            depth: None,
            reads: (0..8).map(h).collect(),
        }),
        SetPipeline(Handle::new(0, 1)),
        SetBindGroup(0, Handle::new(0, 1)),
        Draw(Span { start: 0, end: 3 }, Span { start: 0, end: 1 }),
        EndRenderPass,
        ReadTexture {
            texture: h(8),
            into: 1,
        },
    ]);
    let replies = drawn(&Frame { commands, bytes }, "eight-view heap");
    let pixels = replies.iter().find_map(|r| match &r.body {
        ReplyBody::Readback { bytes, .. } => Some(bytes.as_slice()),
        _ => None,
    });
    let expected: Vec<u8> = (1..=8).flat_map(|i| [i, 0, 0, 255]).collect();
    assert_eq!(pixels, Some(expected.as_slice()));
}

#[test]
#[ignore = "requires a Vulkan driver"]
fn detached_replay_refuses_other_queues_and_lost_generations() {
    let mut device = native(Capabilities::default());
    let mut other = native(Capabilities::default());
    // Without handles, only the replay stamp and the loss check can refuse.
    let mut work = device
        .prepare_detached(Frame {
            commands: vec![],
            bytes: vec![],
        })
        .unwrap();
    let mut answer = |device: &mut VulkanDevice, id| {
        work.replay(device, SubmissionId(id));
        let replies = device.poll();
        replies
            .into_iter()
            .find(|r| r.submission == SubmissionId(id))
            .unwrap()
            .body
    };
    assert!(matches!(answer(&mut other, 1), ReplyBody::Refused(_)));
    assert_eq!(answer(&mut device, 2), ReplyBody::Committed);
    device.lose_device();
    assert!(matches!(answer(&mut device, 3), ReplyBody::Refused(_)));
    device.recover_device().unwrap();
    assert!(matches!(answer(&mut device, 4), ReplyBody::Refused(_)));
}

#[test]
#[ignore = "requires a Vulkan driver"]
fn detached_upload_survives_interleaved_submissions_until_destroyed() {
    let mut device = native(Capabilities::default());
    let handle = Handle::new(1, 1);
    let mut setup = Frame {
        commands: vec![Command::CreateBuffer(
            handle,
            BufferDesc {
                size: 4,
                usage: BufferUsage::COPY_DST,
            },
        )],
        bytes: vec![],
    };
    device.submit(SubmissionId(1), &setup);
    assert_eq!(device.poll()[0].body, ReplyBody::Committed);
    let upload = Frame {
        commands: vec![Command::WriteBuffer {
            buffer: handle,
            offset: 0,
            bytes: ByteRange {
                offset: 0,
                length: 4,
            },
        }],
        bytes: vec![42; 4],
    };
    let mut work = device.prepare_detached(&upload).unwrap();
    device.submit(SubmissionId(2), &upload);
    assert_eq!(device.poll()[0].body, ReplyBody::Committed);
    #[cfg(debug_assertions)]
    device.reset_counters();
    work.replay(&mut device, SubmissionId(3));
    assert_eq!(device.poll()[0].body, ReplyBody::Committed);
    #[cfg(debug_assertions)]
    assert_eq!(device.counters().validation_entries, 0);
    setup.commands[0] = Command::Destroy(Kind::Buffer, Handle::new(1, 1));
    device.submit(SubmissionId(4), &setup);
    assert_eq!(device.poll()[0].body, ReplyBody::Committed);
    work.replay(&mut device, SubmissionId(5));
    assert!(
        matches!(&device.poll()[0].body, ReplyBody::Refused(r) if r.reason.contains("unknown Buffer"))
    );
}
