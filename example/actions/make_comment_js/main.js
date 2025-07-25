export function main(params, claims) {
    const post = Ordinary.getPostObject(8, params.post_uuid);

    if (post) {
        const uuid = Ordinary.insertComment({
            reference: params.post_uuid,
            body: params.body,
            author: claims.user
        });

        return uuid;
    }

    throw new Error(`no post matching uuid: ${params.post_uuid}`);
}
